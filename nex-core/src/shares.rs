//! Link unduh sementara untuk satu file (Phase 3). Disimpan di SQLite, sehingga link tetap
//! ada setelah server berhenti. Token tidak pernah disimpan dalam bentuk asli, hanya hash
//! SHA-256-nya. Link hanya untuk membaca; tidak ada link tulis.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const SHARE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SHARES: i64 = 100;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS storage_shares (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     token_hash TEXT NOT NULL UNIQUE,
     path TEXT NOT NULL,
     expires_ms INTEGER NOT NULL,
     mode TEXT NOT NULL DEFAULT 'read'
 );";

/// Data link untuk admin. Token sengaja tidak ikut.
#[derive(Debug, Serialize)]
pub struct ShareInfo {
    pub id: u64,
    pub path: String,
    pub expires_in_secs: u64,
}

pub struct ShareStore {
    conn: Mutex<Connection>,
}

impl Default for ShareStore {
    /// Registry di memori, dipakai tes dan engine tanpa database.
    fn default() -> Self {
        Self::in_memory().expect("gagal membuat registry link in-memory")
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn hash_token(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl ShareStore {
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

    /// Menghapus link yang sudah kedaluwarsa.
    fn prune(conn: &Connection) -> rusqlite::Result<()> {
        conn.execute(
            "DELETE FROM storage_shares WHERE expires_ms <= ?1",
            params![now_ms()],
        )?;
        Ok(())
    }

    /// Mengembalikan token baru, atau `None` jika link aktif sudah penuh atau penyimpanan gagal.
    pub fn create(&self, path: &str, ttl: Duration) -> Option<String> {
        let conn = self.conn();
        Self::prune(&conn).ok()?;
        let active: i64 = conn
            .query_row("SELECT COUNT(*) FROM storage_shares", [], |r| r.get(0))
            .ok()?;
        if active >= MAX_SHARES {
            return None;
        }
        let token = crate::auth::random_token();
        let expires = now_ms() + ttl.as_millis() as i64;
        conn.execute(
            "INSERT INTO storage_shares (token_hash, path, expires_ms) VALUES (?1, ?2, ?3)",
            params![hash_token(&token), path, expires],
        )
        .ok()?;
        Some(token)
    }

    pub fn path_for(&self, token: &str) -> Option<String> {
        let conn = self.conn();
        Self::prune(&conn).ok()?;
        conn.query_row(
            "SELECT path FROM storage_shares WHERE token_hash = ?1 AND expires_ms > ?2",
            params![hash_token(token), now_ms()],
            |r| r.get(0),
        )
        .ok()
    }

    pub fn list(&self) -> Vec<ShareInfo> {
        let conn = self.conn();
        if Self::prune(&conn).is_err() {
            return Vec::new();
        }
        let now = now_ms();
        let out = match conn.prepare("SELECT id, path, expires_ms FROM storage_shares ORDER BY id") {
            Ok(mut stmt) => match stmt.query_map([], |r| {
                let expires: i64 = r.get(2)?;
                Ok(ShareInfo {
                    id: r.get::<_, i64>(0)? as u64,
                    path: r.get(1)?,
                    expires_in_secs: ((expires - now).max(0) / 1000) as u64,
                })
            }) {
                Ok(rows) => rows.filter_map(Result::ok).collect(),
                Err(_) => Vec::new(),
            },
            Err(_) => Vec::new(),
        };
        out
    }

    pub fn revoke(&self, id: u64) -> bool {
        let conn = self.conn();
        let _ = Self::prune(&conn);
        conn.execute("DELETE FROM storage_shares WHERE id = ?1", params![id as i64])
            .map(|n| n > 0)
            .unwrap_or(false)
    }
}
