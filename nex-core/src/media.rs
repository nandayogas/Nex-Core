//! Pustaka media: indeks video dan audio di penyimpanan. File asli tidak diubah.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS media_items (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     path TEXT NOT NULL UNIQUE,
     kind TEXT NOT NULL,
     size INTEGER NOT NULL,
     modified_ms INTEGER NOT NULL
 );";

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

fn item_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MediaItem> {
    Ok(MediaItem {
        id: r.get(0)?,
        path: r.get(1)?,
        kind: r.get(2)?,
        size: r.get::<_, i64>(3)? as u64,
        modified_ms: r.get(4)?,
    })
}

/// Melewati file tersembunyi, symlink, upload setengah jadi, dan folder `sites`.
fn walk(root: &Path) -> (Vec<(String, &'static str, u64, i64)>, bool) {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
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
                if !(dir == root && name == "sites") {
                    stack.push(path);
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(rel) = path.strip_prefix(root).ok().and_then(|p| p.to_str()) else {
                continue;
            };
            let Some((kind, _)) = info_of(rel) else {
                continue;
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            out.push((rel.to_string(), kind, meta.len(), modified));
        }
    }
    (out, false)
}

impl MediaStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
            tickets: Mutex::new(HashMap::new()),
        })
    }

    pub fn scan(&self, root: &Path) -> rusqlite::Result<ScanReport> {
        let (found, truncated) = walk(root);
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        for (path, kind, size, modified) in &found {
            tx.execute(
                "INSERT INTO media_items (path, kind, size, modified_ms) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path) DO UPDATE SET kind = excluded.kind,
                     size = excluded.size, modified_ms = excluded.modified_ms",
                params![path, kind, *size as i64, modified],
            )?;
        }
        // Catatan yang filenya sudah hilang dibuang, hanya jika pemindaian lengkap.
        if !truncated {
            let present: HashSet<&str> = found.iter().map(|f| f.0.as_str()).collect();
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

    /// `kind` dan `query` kosong berarti semua.
    pub fn list(&self, kind: &str, query: &str) -> rusqlite::Result<Vec<MediaItem>> {
        let conn = lock(&self.conn);
        let mut stmt = conn.prepare(
            "SELECT id, path, kind, size, modified_ms FROM media_items
             WHERE (?1 = '' OR kind = ?1) AND (?2 = '' OR instr(lower(path), lower(?2)) > 0)
             ORDER BY lower(path) LIMIT 5000",
        )?;
        let rows = stmt.query_map(params![kind, query], item_from_row)?;
        rows.collect()
    }

    pub fn get(&self, id: i64) -> rusqlite::Result<Option<MediaItem>> {
        lock(&self.conn)
            .query_row(
                "SELECT id, path, kind, size, modified_ms FROM media_items WHERE id = ?1",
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
