//! Registry situs statis (Phase 5).
//! Setiap situs adalah folder `sites/<nama>` di penyimpanan NEX VPS.
//! Status aktif dan daftar situs disimpan di SQLite. File situs tetap di penyimpanan
//! dan tidak dihapus saat situs dihapus dari registry.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// Nama situs: huruf, angka, `-`, dan `_`, maksimal 64 karakter.
/// Pembatasan ini juga mencegah path traversal, karena `/` dan `.` tidak diizinkan.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
    pub name: String,
    pub active: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SiteError {
    InvalidName,
    Exists,
    NotFound,
    Internal(String),
}

/// Batas jumlah baris log akses. Baris paling lama dibuang agar penyimpanan tetap kecil.
const MAX_ACCESS_ROWS: i64 = 5000;

const ACCESS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_access (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     ts INTEGER NOT NULL,
     site TEXT NOT NULL,
     path TEXT NOT NULL,
     status INTEGER NOT NULL,
     ip TEXT NOT NULL
 );";

/// Satu baris log akses situs.
#[derive(Debug, Clone, Serialize)]
pub struct AccessEntry {
    pub ts: i64,
    pub site: String,
    pub path: String,
    pub status: u16,
    pub ip: String,
}

const HOST_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_host (
     hostname TEXT PRIMARY KEY,
     site TEXT NOT NULL UNIQUE
 );";

/// Hostname huruf kecil, angka, `-`, dan `.`. IP dan `localhost` ditolak agar
/// dashboard tidak bisa tertutup oleh situs.
pub fn valid_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host != "localhost"
        && host.chars().any(|c| c.is_ascii_lowercase())
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

pub struct SiteStore {
    conn: Mutex<Connection>,
}

fn internal(e: rusqlite::Error) -> SiteError {
    SiteError::Internal(e.to_string())
}

impl SiteStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(HOST_SCHEMA)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sites (
                 name TEXT PRIMARY KEY,
                 active INTEGER NOT NULL DEFAULT 1
             );",
        )?;
        conn.execute_batch(ACCESS_SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Mendaftarkan situs baru dalam keadaan aktif.
    pub fn create(&self, name: &str) -> Result<(), SiteError> {
        if !valid_name(name) {
            return Err(SiteError::InvalidName);
        }
        let changed = self
            .conn()
            .execute(
                "INSERT OR IGNORE INTO sites (name, active) VALUES (?1, 1)",
                params![name],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::Exists)
        } else {
            Ok(())
        }
    }

    pub fn set_active(&self, name: &str, active: bool) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE sites SET active = ?2 WHERE name = ?1",
                params![name, active as i64],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Mengatur hostname sebuah situs. String kosong menghapus hostname.
    pub fn set_host(&self, name: &str, host: &str) -> Result<(), SiteError> {
        let host = host.trim().to_ascii_lowercase();
        if !host.is_empty() && !valid_hostname(&host) {
            return Err(SiteError::InvalidName);
        }
        let conn = self.conn();
        let found: Option<i64> = conn
            .query_row("SELECT 1 FROM sites WHERE name = ?1", params![name], |r| r.get(0))
            .optional()
            .map_err(internal)?;
        if found.is_none() {
            return Err(SiteError::NotFound);
        }
        if !host.is_empty() {
            let owner: Option<String> = conn
                .query_row("SELECT site FROM site_host WHERE hostname = ?1", params![host], |r| r.get(0))
                .optional()
                .map_err(internal)?;
            if owner.is_some_and(|o| o != name) {
                return Err(SiteError::Exists);
            }
        }
        conn.execute("DELETE FROM site_host WHERE site = ?1", params![name])
            .map_err(internal)?;
        if !host.is_empty() {
            conn.execute(
                "INSERT INTO site_host (hostname, site) VALUES (?1, ?2)",
                params![host, name],
            )
            .map_err(internal)?;
        }
        Ok(())
    }

    /// Nama situs pemilik hostname, jika ada.
    pub fn site_for_host(&self, host: &str) -> Result<Option<String>, SiteError> {
        self.conn()
            .query_row("SELECT site FROM site_host WHERE hostname = ?1", params![host], |r| r.get(0))
            .optional()
            .map_err(internal)
    }

    /// Menghapus situs dari registry saja. Folder dan file situs tetap ada.
    pub fn delete(&self, name: &str) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute("DELETE FROM sites WHERE name = ?1", params![name])
            .map_err(internal)?;
        self.conn()
            .execute("DELETE FROM site_host WHERE site = ?1", params![name])
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    /// `true` hanya jika situs terdaftar dan aktif.
    pub fn is_active(&self, name: &str) -> Result<bool, SiteError> {
        let active: Option<i64> = self
            .conn()
            .query_row(
                "SELECT active FROM sites WHERE name = ?1",
                params![name],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        Ok(active == Some(1))
    }

    /// Mencatat satu permintaan ke situs. Baris lama dibuang jika melewati batas.
    pub fn record_access(&self, site: &str, path: &str, status: u16, ip: &str) -> Result<(), SiteError> {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let path: String = path.chars().take(256).collect();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO site_access (ts, site, path, status, ip) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ts, site, path, status as i64, ip],
        )
        .map_err(internal)?;
        conn.execute(
            "DELETE FROM site_access WHERE id <= (SELECT MAX(id) FROM site_access) - ?1",
            params![MAX_ACCESS_ROWS],
        )
        .map_err(internal)?;
        Ok(())
    }

    /// Log akses terbaru dulu. `site` kosong berarti semua situs.
    pub fn access_logs(&self, site: Option<&str>, limit: i64) -> Result<Vec<AccessEntry>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT ts, site, path, status, ip FROM site_access
                 WHERE ?1 IS NULL OR site = ?1
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![site, limit], |r| {
                Ok(AccessEntry {
                    ts: r.get(0)?,
                    site: r.get(1)?,
                    path: r.get(2)?,
                    status: r.get::<_, i64>(3)? as u16,
                    ip: r.get(4)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    pub fn list(&self) -> Result<Vec<Site>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT name, active FROM sites ORDER BY name")
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Site {
                    name: r.get(0)?,
                    active: r.get::<_, i64>(1)? == 1,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }
}

/// Tipe konten berdasarkan akhiran file. Yang tidak dikenal dikirim sebagai biner.
pub fn mime_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}
