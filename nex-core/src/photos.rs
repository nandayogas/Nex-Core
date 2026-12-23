//! Backup foto (Phase 4). Foto disimpan di `photos/<album>/<nama>` di penyimpanan NEX.
//! Duplikat isi dicek dengan SHA-256. Jika nama yang sama diunggah dengan isi berbeda,
//! versi lama disimpan di `photos/.versions/` dan dibatasi `MAX_VERSIONS` per foto.
//! Metadata disimpan di SQLite (tabel `photo_items` dan `photo_versions`).

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection};
use serde::Serialize;

pub const PHOTO_DIR: &str = "photos";
pub const VERSION_DIR: &str = "photos/.versions";
pub const MAX_VERSIONS: i64 = 3;
const ALLOWED_EXTS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "heic", "gif"];

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS photo_items (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     path TEXT NOT NULL UNIQUE,
     sha256 TEXT NOT NULL,
     size INTEGER NOT NULL,
     created_ms INTEGER NOT NULL
 );
 CREATE INDEX IF NOT EXISTS photo_items_sha ON photo_items(sha256);
 CREATE TABLE IF NOT EXISTS photo_versions (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     photo_id INTEGER NOT NULL,
     version_path TEXT NOT NULL UNIQUE,
     sha256 TEXT NOT NULL,
     size INTEGER NOT NULL,
     created_ms INTEGER NOT NULL
 );
 CREATE INDEX IF NOT EXISTS photo_versions_photo ON photo_versions(photo_id);";

#[derive(Debug, Clone, Serialize)]
pub struct PhotoItem {
    pub id: i64,
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub created_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoVersion {
    pub id: i64,
    pub photo_id: i64,
    pub version_path: String,
    pub sha256: String,
    pub size: u64,
    pub created_ms: i64,
}

pub struct PhotoStore {
    conn: Mutex<Connection>,
}

impl Default for PhotoStore {
    fn default() -> Self {
        Self::in_memory().expect("gagal membuat registry foto in-memory")
    }
}

/// Nama album memakai aturan yang sama dengan situs: huruf, angka, `-`, dan `_`.
pub fn valid_album(album: &str) -> bool {
    crate::sites::valid_name(album)
}

/// Nama file foto: tidak boleh memuat pemisah path, tidak boleh diawali titik,
/// dan harus berekstensi yang diizinkan.
pub fn valid_file_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 128 || name.starts_with('.') {
        return false;
    }
    if name.contains('/') || name.contains('\\') || name.chars().any(|c| c.is_control()) {
        return false;
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty() && ALLOWED_EXTS.contains(&ext.to_ascii_lowercase().as_str())
        }
        None => false,
    }
}

/// Ekstensi file dalam huruf kecil, untuk nama file versi.
pub fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Mengenali tipe gambar dari beberapa byte pertama. `None` berarti bukan tipe yang didukung.
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        let brand = &head[8..12];
        if matches!(brand, b"heic" | b"heix" | b"mif1" | b"msf1") {
            return Some("image/heic");
        }
    }
    None
}

/// Teks hex dari digest SHA-256.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Escape karakter khusus LIKE agar pencarian nama memakai teks biasa.
fn like_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn item_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PhotoItem> {
    Ok(PhotoItem {
        id: r.get(0)?,
        path: r.get(1)?,
        sha256: r.get(2)?,
        size: r.get::<_, i64>(3)? as u64,
        created_ms: r.get(4)?,
    })
}

fn version_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PhotoVersion> {
    Ok(PhotoVersion {
        id: r.get(0)?,
        photo_id: r.get(1)?,
        version_path: r.get(2)?,
        sha256: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        created_ms: r.get(5)?,
    })
}

const ITEM_COLUMNS: &str = "id, path, sha256, size, created_ms";
const VERSION_COLUMNS: &str = "id, photo_id, version_path, sha256, size, created_ms";

impl PhotoStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(SCHEMA)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn by_path(&self, path: &str) -> rusqlite::Result<Option<PhotoItem>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM photo_items WHERE path = ?1"
        ))?;
        let mut rows = stmt.query_map(params![path], item_from_row)?;
        rows.next().transpose()
    }

    pub fn by_sha(&self, sha256: &str) -> rusqlite::Result<Option<PhotoItem>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM photo_items WHERE sha256 = ?1 ORDER BY id LIMIT 1"
        ))?;
        let mut rows = stmt.query_map(params![sha256], item_from_row)?;
        rows.next().transpose()
    }

    /// Semua foto dengan isi yang sama, terlama di atas.
    pub fn all_by_sha(&self, sha256: &str) -> rusqlite::Result<Vec<PhotoItem>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM photo_items WHERE sha256 = ?1 ORDER BY id"
        ))?;
        let rows = stmt.query_map(params![sha256], item_from_row)?;
        rows.collect()
    }

    pub fn get(&self, id: i64) -> rusqlite::Result<Option<PhotoItem>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM photo_items WHERE id = ?1"
        ))?;
        let mut rows = stmt.query_map(params![id], item_from_row)?;
        rows.next().transpose()
    }

    /// Daftar foto. `album` kosong berarti semua album. `q` mencari di nama file, tanpa membedakan huruf.
    pub fn list(&self, album: &str, q: &str, limit: i64) -> rusqlite::Result<Vec<PhotoItem>> {
        let prefix = if album.is_empty() {
            format!("{PHOTO_DIR}/%")
        } else {
            format!("{PHOTO_DIR}/{}/%", like_escape(album))
        };
        let needle = format!("%{}%", like_escape(&q.trim().to_lowercase()));
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM photo_items
             WHERE path LIKE ?1 ESCAPE '\\' AND lower(path) LIKE ?2 ESCAPE '\\'
             ORDER BY created_ms DESC, id DESC LIMIT ?3"
        ))?;
        let rows = stmt.query_map(params![prefix, needle, limit], item_from_row)?;
        rows.collect()
    }

    pub fn insert(&self, path: &str, sha256: &str, size: u64, now_ms: i64) -> rusqlite::Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO photo_items (path, sha256, size, created_ms) VALUES (?1, ?2, ?3, ?4)",
            params![path, sha256, size as i64, now_ms],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Mengganti isi foto yang sekarang dengan isi baru.
    pub fn replace_current(&self, id: i64, sha256: &str, size: u64) -> rusqlite::Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE photo_items SET sha256 = ?2, size = ?3 WHERE id = ?1",
            params![id, sha256, size as i64],
        )?;
        Ok(())
    }

    /// Mencatat versi lama. Versi paling lama di atas `MAX_VERSIONS` dihapus dari database,
    /// dan path file-nya dikembalikan agar pemanggil bisa menghapus filenya.
    pub fn add_version(
        &self,
        photo_id: i64,
        version_path: &str,
        sha256: &str,
        size: u64,
        now_ms: i64,
    ) -> rusqlite::Result<Vec<String>> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO photo_versions (photo_id, version_path, sha256, size, created_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![photo_id, version_path, sha256, size as i64, now_ms],
        )?;
        let mut stmt = conn.prepare(
            "SELECT id, version_path FROM photo_versions WHERE photo_id = ?1
             ORDER BY id DESC LIMIT -1 OFFSET ?2",
        )?;
        let old: Vec<(i64, String)> = stmt
            .query_map(params![photo_id, MAX_VERSIONS], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        let mut removed = Vec::new();
        for (id, path) in old {
            conn.execute("DELETE FROM photo_versions WHERE id = ?1", params![id])?;
            removed.push(path);
        }
        Ok(removed)
    }

    pub fn versions(&self, photo_id: i64) -> rusqlite::Result<Vec<PhotoVersion>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {VERSION_COLUMNS} FROM photo_versions WHERE photo_id = ?1 ORDER BY id DESC"
        ))?;
        let rows = stmt.query_map(params![photo_id], version_from_row)?;
        rows.collect()
    }

    pub fn version(&self, id: i64) -> rusqlite::Result<Option<PhotoVersion>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {VERSION_COLUMNS} FROM photo_versions WHERE id = ?1"
        ))?;
        let mut rows = stmt.query_map(params![id], version_from_row)?;
        rows.next().transpose()
    }

    pub fn remove_version(&self, id: i64) -> rusqlite::Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM photo_versions WHERE id = ?1", params![id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_allowed_names_only() {
        assert!(valid_file_name("liburan.JPG"));
        assert!(valid_file_name("a.heic"));
        assert!(!valid_file_name(".tersembunyi.jpg"));
        assert!(!valid_file_name("../x.jpg"));
        assert!(!valid_file_name("a/b.jpg"));
        assert!(!valid_file_name("catatan.txt"));
        assert!(!valid_file_name("tanpa-ekstensi"));
    }

    #[test]
    fn sniffs_real_signatures() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some("image/jpeg"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(sniff(b"GIF89a...."), Some("image/gif"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"\0\0\0\x18ftypheic...."), Some("image/heic"));
        assert_eq!(sniff(b"<html>bukan gambar</html>"), None);
    }

    #[test]
    fn like_escape_protects_wildcards() {
        assert_eq!(like_escape("100%_a"), "100\\%\\_a");
    }
}
