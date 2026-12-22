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
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sites (
                 name TEXT PRIMARY KEY,
                 active INTEGER NOT NULL DEFAULT 1
             );",
        )?;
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

    /// Menghapus situs dari registry saja. Folder dan file situs tetap ada.
    pub fn delete(&self, name: &str) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute("DELETE FROM sites WHERE name = ?1", params![name])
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
