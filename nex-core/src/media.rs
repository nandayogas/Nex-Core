//! Pustaka media: indeks video dan audio di folder `media/` penyimpanan.
//! File asli tidak diubah. Poster dan subtitle diambil dari file pendamping
//! dengan nama yang sama, misalnya `Judul (2019).jpg` dan `Judul (2019).srt`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// Folder di dalam penyimpanan yang dipindai. Hanya isinya yang diindeks.
pub const MEDIA_DIR: &str = "media";
/// Batas ukuran poster dan subtitle yang dibaca ke memori.
pub const MAX_SIDECAR_BYTES: u64 = 10 * 1024 * 1024;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS media_items (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     path TEXT NOT NULL UNIQUE,
     kind TEXT NOT NULL,
     size INTEGER NOT NULL,
     modified_ms INTEGER NOT NULL
 );";

/// Kolom tambahan. Ditambahkan satu per satu jika belum ada, jadi aman untuk database lama.
const ADDED_COLUMNS: [(&str, &str); 4] = [
    ("title", "TEXT NOT NULL DEFAULT ''"),
    ("year", "INTEGER"),
    ("poster_path", "TEXT"),
    ("subtitle_path", "TEXT"),
];

const COLUMNS: &str = "id, path, kind, size, modified_ms, title, year, poster_path, subtitle_path";
const POSTER_EXTS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const SUBTITLE_EXTS: [&str; 2] = ["vtt", "srt"];

const MAX_VISITED: usize = 20_000;
const MAX_ITEMS: usize = 5_000;
const TICKET_TTL: Duration = Duration::from_secs(4 * 60 * 60);
const MAX_TICKETS: usize = 256;

#[derive(Debug, Clone, Serialize)]
pub struct MediaItem {
    pub id: i64,
    pub path: String,
    pub kind: String,
    pub size: u64,
    pub modified_ms: i64,
    pub title: String,
    pub year: Option<i64>,
    pub poster_path: Option<String>,
    pub subtitle_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ScanReport {
    pub found: usize,
    pub truncated: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ByteRange {
    Full,
    Partial(u64, u64),
    Unsatisfiable,
}

struct Found {
    path: String,
    kind: &'static str,
    size: u64,
    modified: i64,
    title: String,
    year: Option<i64>,
    poster: Option<String>,
    subtitle: Option<String>,
}

struct Ticket {
    media_id: i64,
    session: String,
    created: Instant,
}

pub struct MediaStore {
    conn: Mutex<Connection>,
    tickets: Mutex<HashMap<String, Ticket>>,
}

impl Default for MediaStore {
    fn default() -> Self {
        Connection::open_in_memory()
            .and_then(Self::from_connection)
            .expect("gagal membuat registry media in-memory")
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn info_of(path: &str) -> Option<(&'static str, &'static str)> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" => ("video", "video/mp4"),
        "webm" => ("video", "video/webm"),
        "mkv" => ("video", "video/x-matroska"),
        "mov" => ("video", "video/quicktime"),
        "mp3" => ("audio", "audio/mpeg"),
        "m4a" => ("audio", "audio/mp4"),
        "aac" => ("audio", "audio/aac"),
        "ogg" | "opus" => ("audio", "audio/ogg"),
        "wav" => ("audio", "audio/wav"),
        "flac" => ("audio", "audio/flac"),
        _ => return None,
    })
}

pub fn mime_of(path: &str) -> &'static str {
    info_of(path).map_or("application/octet-stream", |i| i.1)
}

/// Tipe isi untuk poster. `None` jika ekstensinya bukan gambar yang didukung.
pub fn poster_mime(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => return None,
    })
}

/// Satu range saja. Header yang tidak dipahami diabaikan (file dikirim utuh).
pub fn parse_range(header: Option<&str>, len: u64) -> ByteRange {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return ByteRange::Full;
    };
    if spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((a, b)) = spec.split_once('-') else {
        return ByteRange::Full;
    };
    let last = len.saturating_sub(1);
    let (start, end) = if a.is_empty() {
        match b.parse::<u64>() {
            Ok(0) => return ByteRange::Unsatisfiable,
            Ok(n) => (len.saturating_sub(n), last),
            Err(_) => return ByteRange::Full,
        }
    } else {
        let Ok(start) = a.parse::<u64>() else {
            return ByteRange::Full;
        };
        let end = if b.is_empty() {
            last
        } else {
            match b.parse::<u64>() {
                Ok(e) if e >= start => e.min(last),
                _ => return ByteRange::Full,
            }
        };
        (start, end)
    };
    if start >= len {
        ByteRange::Unsatisfiable
    } else {
        ByteRange::Partial(start, end)
    }
}

/// Judul dan tahun dari nama file tanpa ekstensi.
/// `Judul Film (2019)` menjadi ("Judul Film", Some(2019)). Tanpa tahun, judul sama dengan nama.
pub fn parse_title(stem: &str) -> (String, Option<i64>) {
    let base = stem
        .replace(['_', '.'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut year = None;
    let mut title = base.clone();
    if base.ends_with(')') {
        if let Some(open) = base.rfind('(') {
            let inner = base[open + 1..base.len() - 1].trim();
            let is_year = inner.len() == 4
                && inner.chars().all(|c| c.is_ascii_digit())
                && (inner.starts_with("19") || inner.starts_with("20"));
            if is_year {
                year = inner.parse::<i64>().ok();
                title = base[..open].trim().to_string();
            }
        }
    }
    if title.is_empty() {
        title = base;
    }
    (title, year)
}

/// Mengubah SRT menjadi WebVTT. Hanya baris waktu yang diubah (koma menjadi titik).
pub fn srt_to_vtt(input: &str) -> String {
    let normalized = input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len() + 16);
    out.push_str("WEBVTT\n\n");
    for line in normalized.lines() {
        if line.contains("-->") {
            out.push_str(&line.replace(',', "."));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn item_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MediaItem> {
    Ok(MediaItem {
        id: r.get(0)?,
        path: r.get(1)?,
        kind: r.get(2)?,
        size: r.get::<_, i64>(3)? as u64,
        modified_ms: r.get(4)?,
        title: r.get(5)?,
        year: r.get(6)?,
        poster_path: r.get(7)?,
        subtitle_path: r.get(8)?,
    })
}

/// Pendamping dengan nama sama dan ekstensi yang diizinkan. Path-nya relatif ke penyimpanan.
fn sidecar(path: &Path, storage_root: &Path, exts: &[&str]) -> Option<String> {
    exts.iter().find_map(|ext| {
        let candidate = path.with_extension(ext);
        if !fs::metadata(&candidate).ok()?.is_file() {
            return None;
        }
        candidate
            .strip_prefix(storage_root)
            .ok()?
            .to_str()
            .map(str::to_string)
    })
}

/// Melewati file tersembunyi, symlink, dan upload setengah jadi.
/// `media_root` berada di dalam `storage_root`, dan path hasil relatif ke `storage_root`.
fn walk(storage_root: &Path, media_root: &Path) -> (Vec<Found>, bool) {
    let mut out = Vec::new();
    let mut stack = vec![media_root.to_path_buf()];
    let mut visited = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_VISITED || out.len() >= MAX_ITEMS {
                return (out, true);
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.ends_with(crate::storage::PART_SUFFIX) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(rel) = path.strip_prefix(storage_root).ok().and_then(|p| p.to_str()) else {
                continue;
            };
            let Some((kind, _)) = info_of(rel) else {
                continue;
            };
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let (title, year) = parse_title(stem);
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            out.push(Found {
                path: rel.to_string(),
                kind,
                size: meta.len(),
                modified,
                title,
                year,
                poster: sidecar(&path, storage_root, &POSTER_EXTS),
                subtitle: sidecar(&path, storage_root, &SUBTITLE_EXTS),
            });
        }
    }
    (out, false)
}

/// Menambah kolom yang belum ada. Baris lama tidak diubah.
fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let existing: HashSet<String> = conn
        .prepare("PRAGMA table_info(media_items)")?
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<rusqlite::Result<_>>()?;
    for (name, decl) in ADDED_COLUMNS {
        if !existing.contains(name) {
            conn.execute_batch(&format!("ALTER TABLE media_items ADD COLUMN {name} {decl};"))?;
        }
    }
    Ok(())
}

impl MediaStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            tickets: Mutex::new(HashMap::new()),
        })
    }

    /// Memindai `<storage_root>/media`. Folder dibuat jika belum ada.
    pub fn scan(&self, storage_root: &Path) -> rusqlite::Result<ScanReport> {
        let media_root = storage_root.join(MEDIA_DIR);
        // Gagal membuat folder tidak menggagalkan pemindaian: hasilnya kosong.
        let _ = fs::create_dir_all(&media_root);
        let (found, truncated) = walk(storage_root, &media_root);
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        for f in &found {
            tx.execute(
                "INSERT INTO media_items
                     (path, kind, size, modified_ms, title, year, poster_path, subtitle_path)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(path) DO UPDATE SET kind = excluded.kind,
                     size = excluded.size, modified_ms = excluded.modified_ms,
                     title = excluded.title, year = excluded.year,
                     poster_path = excluded.poster_path,
                     subtitle_path = excluded.subtitle_path",
                params![
                    &f.path,
                    f.kind,
                    f.size as i64,
                    f.modified,
                    &f.title,
                    f.year,
                    f.poster.as_ref(),
                    f.subtitle.as_ref()
                ],
            )?;
        }
        // Catatan yang filenya sudah hilang dibuang, hanya jika pemindaian lengkap.
        if !truncated {
            let present: HashSet<&str> = found.iter().map(|f| f.path.as_str()).collect();
            let known: Vec<String> = tx
                .prepare("SELECT path FROM media_items")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for path in known.iter().filter(|p| !present.contains(p.as_str())) {
                tx.execute("DELETE FROM media_items WHERE path = ?1", params![path])?;
            }
        }
        tx.commit()?;
        Ok(ScanReport {
            found: found.len(),
            truncated,
        })
    }

    /// `kind` kosong berarti semua. `query` kosong berarti tanpa filter.
    /// Pencarian mencocokkan path dan judul, tanpa membedakan huruf besar kecil.
    pub fn list(&self, kind: &str, query: &str) -> rusqlite::Result<Vec<MediaItem>> {
        let conn = lock(&self.conn);
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM media_items
             WHERE (?1 = '' OR kind = ?1)
               AND (?2 = '' OR instr(lower(path), lower(?2)) > 0
                    OR instr(lower(title), lower(?2)) > 0)
             ORDER BY lower(path) LIMIT 5000"
        ))?;
        let rows = stmt.query_map(params![kind, query], item_from_row)?;
        rows.collect()
    }

    pub fn get(&self, id: i64) -> rusqlite::Result<Option<MediaItem>> {
        lock(&self.conn)
            .query_row(
                &format!("SELECT {COLUMNS} FROM media_items WHERE id = ?1"),
                params![id],
                item_from_row,
            )
            .optional()
    }

    pub fn issue_ticket(&self, media_id: i64, session: &str) -> String {
        let token = crate::auth::random_token();
        let mut map = lock(&self.tickets);
        map.retain(|_, t| t.created.elapsed() < TICKET_TTL);
        if map.len() >= MAX_TICKETS {
            let oldest = map
                .iter()
                .min_by_key(|(_, t)| t.created)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                map.remove(&k);
            }
        }
        map.insert(
            token.clone(),
            Ticket {
                media_id,
                session: session.to_string(),
                created: Instant::now(),
            },
        );
        token
    }

    pub fn ticket(&self, token: &str) -> Option<(i64, String)> {
        lock(&self.tickets)
            .get(token)
            .filter(|t| t.created.elapsed() < TICKET_TTL)
            .map(|t| (t.media_id, t.session.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_title_reads_year_in_parentheses() {
        assert_eq!(parse_title("Film Contoh (2019)"), ("Film Contoh".to_string(), Some(2019)));
        assert_eq!(parse_title("lagu_biasa"), ("lagu biasa".to_string(), None));
        assert_eq!(parse_title("Film (1800)"), ("Film (1800)".to_string(), None));
        assert_eq!(parse_title("(2019)"), ("(2019)".to_string(), Some(2019)));
    }

    #[test]
    fn srt_becomes_webvtt_and_only_times_change() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\nHalo, dunia\r\n";
        assert_eq!(
            srt_to_vtt(srt),
            "WEBVTT\n\n1\n00:00:01.000 --> 00:00:03.500\nHalo, dunia\n"
        );
    }

    #[test]
    fn poster_mime_accepts_only_images() {
        assert_eq!(poster_mime("a/Film.JPG"), Some("image/jpeg"));
        assert_eq!(poster_mime("a/Film.png"), Some("image/png"));
        assert_eq!(poster_mime("a/Film.mp4"), None);
    }

    #[test]
    fn migrate_adds_columns_and_keeps_old_rows() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media_items (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT NOT NULL UNIQUE,
                 kind TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 modified_ms INTEGER NOT NULL
             );
             INSERT INTO media_items (path, kind, size, modified_ms)
                 VALUES ('media/a.mp3', 'audio', 3, 1);",
        )
        .unwrap();
        let store = MediaStore::from_connection(conn).unwrap();
        let item = store.get(1).unwrap().unwrap();
        assert_eq!(item.path, "media/a.mp3");
        assert_eq!(item.title, "");
        assert_eq!(item.year, None);
        assert_eq!(item.subtitle_path, None);
    }
}
