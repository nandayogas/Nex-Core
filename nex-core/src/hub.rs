//! Registry NEX lain yang dikenali perangkat ini (Phase 5). Yang disimpan hanya nama dan
//! alamat. Token tiap node TIDAK disimpan di sini; Android menyimpannya di Keystore.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub const MAX_NODES: i64 = 20;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS hub_nodes (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     name TEXT NOT NULL,
     base_url TEXT NOT NULL UNIQUE,
     status TEXT NOT NULL DEFAULT 'unknown',
     last_seen_ms INTEGER NOT NULL DEFAULT 0
 );";

#[derive(Debug, Clone, Serialize)]
pub struct HubNode {
    pub id: i64,
    pub name: String,
    pub base_url: String,
    pub status: String,
    pub last_seen_ms: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HubError {
    InvalidName,
    InvalidUrl,
    Exists,
    Full,
    NotFound,
    Internal,
}

pub struct HubStore {
    conn: Mutex<Connection>,
}

impl Default for HubStore {
    fn default() -> Self {
        Self::in_memory().expect("gagal membuat registry node in-memory")
    }
}

/// Nama node: 1 sampai 64 karakter, tanpa karakter kontrol.
pub fn valid_name(name: &str) -> bool {
    let t = name.trim();
    !t.is_empty() && t.chars().count() <= 64 && !t.chars().any(|c| c.is_control())
}

/// Alamat node harus `http://` atau `https://`, tanpa spasi. Garis miring di akhir dibuang.
pub fn normalize_url(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/');
    let rest = u
        .strip_prefix("http://")
        .or_else(|| u.strip_prefix("https://"))?;
    if rest.is_empty() || u.len() > 256 || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(u.to_string())
}

fn internal(_: rusqlite::Error) -> HubError {
    HubError::Internal
}

impl HubStore {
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

    pub fn list(&self) -> Result<Vec<HubNode>, HubError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT id, name, base_url, status, last_seen_ms FROM hub_nodes ORDER BY id")
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(HubNode {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    base_url: r.get(2)?,
                    status: r.get(3)?,
                    last_seen_ms: r.get(4)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    pub fn add(&self, name: &str, url: &str) -> Result<i64, HubError> {
        if !valid_name(name) {
            return Err(HubError::InvalidName);
        }
        let url = normalize_url(url).ok_or(HubError::InvalidUrl)?;
        let conn = self.conn();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM hub_nodes", [], |r| r.get(0))
            .map_err(internal)?;
        if count >= MAX_NODES {
            return Err(HubError::Full);
        }
        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM hub_nodes WHERE base_url = ?1",
                params![url],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        if exists.is_some() {
            return Err(HubError::Exists);
        }
        conn.execute(
            "INSERT INTO hub_nodes (name, base_url) VALUES (?1, ?2)",
            params![name.trim(), url],
        )
        .map_err(internal)?;
        Ok(conn.last_insert_rowid())
    }

    pub fn remove(&self, id: i64) -> Result<(), HubError> {
        let n = self
            .conn()
            .execute("DELETE FROM hub_nodes WHERE id = ?1", params![id])
            .map_err(internal)?;
        if n == 0 {
            Err(HubError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Mencatat hasil pengecekan terakhir sebuah node.
    pub fn set_status(&self, id: i64, status: &str, now_ms: i64) -> Result<(), HubError> {
        let n = self
            .conn()
            .execute(
                "UPDATE hub_nodes SET status = ?2, last_seen_ms = ?3 WHERE id = ?1",
                params![id, status, now_ms],
            )
            .map_err(internal)?;
        if n == 0 {
            Err(HubError::NotFound)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_rules() {
        assert_eq!(
            normalize_url("http://192.168.1.5:8080/"),
            Some("http://192.168.1.5:8080".to_string())
        );
        assert_eq!(normalize_url("ftp://x"), None);
        assert_eq!(normalize_url("http://"), None);
        assert_eq!(normalize_url("http://a b"), None);
    }

    #[test]
    fn add_list_remove_and_duplicates() {
        let s = HubStore::in_memory().unwrap();
        let id = s.add("Rumah", "http://10.0.0.2:8080").unwrap();
        assert_eq!(s.add("Lagi", "http://10.0.0.2:8080/"), Err(HubError::Exists));
        assert_eq!(s.list().unwrap().len(), 1);
        s.set_status(id, "online", 5).unwrap();
        assert_eq!(s.list().unwrap()[0].status, "online");
        s.remove(id).unwrap();
        assert_eq!(s.remove(id), Err(HubError::NotFound));
    }

    #[test]
    fn rejects_bad_name() {
        let s = HubStore::in_memory().unwrap();
        assert_eq!(s.add("   ", "http://a.b"), Err(HubError::InvalidName));
    }
}
