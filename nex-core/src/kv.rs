//! Database key-value untuk developer. Tabelnya terpisah dari data internal
//! (admin, sesi, token), jadi data internal tidak pernah bisa dibaca lewat sini.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const MAX_ROWS: i64 = 10_000;
const MAX_VALUE_BYTES: usize = 64 * 1024;
const MAX_NAME_CHARS: usize = 64;
const PAGE: i64 = 200;

#[derive(Debug, PartialEq, Eq)]
pub enum KvError {
    InvalidName,
    TooLarge,
    Full,
    Internal(String),
}

#[derive(Debug, Serialize)]
pub struct CollectionInfo {
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct KvItem {
    pub key: String,
    pub value: serde_json::Value,
    pub updated_ms: i64,
}

pub struct KvStore {
    conn: Mutex<Connection>,
}

fn internal(e: rusqlite::Error) -> KvError {
    KvError::Internal(e.to_string())
}

fn check_name(name: &str) -> Result<(), KvError> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME_CHARS
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
    if ok {
        Ok(())
    } else {
        Err(KvError::InvalidName)
    }
}

impl KvStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv (
                 collection TEXT NOT NULL,
                 key TEXT NOT NULL,
                 value TEXT NOT NULL,
                 updated_ms INTEGER NOT NULL,
                 PRIMARY KEY (collection, key)
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn collections(&self) -> Result<Vec<CollectionInfo>, KvError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT collection, COUNT(*) FROM kv GROUP BY collection ORDER BY collection")
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CollectionInfo {
                    name: r.get(0)?,
                    count: r.get(1)?,
                })
            })
            .map_err(internal)?;
        let list = rows.collect::<Result<Vec<_>, _>>().map_err(internal);
        list
    }

    /// Maksimal 200 item pertama, urut berdasarkan key.
    pub fn items(&self, collection: &str) -> Result<Vec<KvItem>, KvError> {
        check_name(collection)?;
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT key, value, updated_ms FROM kv WHERE collection = ?1 ORDER BY key LIMIT ?2")
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![collection, PAGE], |r| {
                let raw: String = r.get(1)?;
                Ok(KvItem {
                    key: r.get(0)?,
                    value: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                    updated_ms: r.get(2)?,
                })
            })
            .map_err(internal)?;
        let list = rows.collect::<Result<Vec<_>, _>>().map_err(internal);
        list
    }

    pub fn set(&self, collection: &str, key: &str, value: &serde_json::Value) -> Result<(), KvError> {
        check_name(collection)?;
        check_name(key)?;
        let text = value.to_string();
        if text.len() > MAX_VALUE_BYTES {
            return Err(KvError::TooLarge);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let conn = self.conn();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM kv WHERE collection = ?1 AND key = ?2",
                params![collection, key],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        if exists.is_none() {
            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM kv", [], |r| r.get(0))
                .map_err(internal)?;
            if total >= MAX_ROWS {
                return Err(KvError::Full);
            }
        }
        conn.execute(
            "INSERT INTO kv (collection, key, value, updated_ms) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(collection, key) DO UPDATE SET value = excluded.value, updated_ms = excluded.updated_ms",
            params![collection, key, text, now],
        )
        .map_err(internal)?;
        Ok(())
    }

    pub fn delete(&self, collection: &str, key: &str) -> Result<bool, KvError> {
        check_name(collection)?;
        check_name(key)?;
        let conn = self.conn();
        let n = conn
            .execute(
                "DELETE FROM kv WHERE collection = ?1 AND key = ?2",
                params![collection, key],
            )
            .map_err(internal)?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn set_read_update_delete() {
        let db = KvStore::in_memory().unwrap();
        db.set("notes", "a", &json!({"n": 1})).unwrap();
        db.set("notes", "a", &json!({"n": 2})).unwrap();
        let items = db.items("notes").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, json!({"n": 2}));
        assert_eq!(db.collections().unwrap()[0].count, 1);
        assert_eq!(db.delete("notes", "a"), Ok(true));
        assert_eq!(db.delete("notes", "a"), Ok(false));
    }

    #[test]
    fn rejects_bad_names_and_large_values() {
        let db = KvStore::in_memory().unwrap();
        assert_eq!(db.set("", "a", &json!(1)), Err(KvError::InvalidName));
        assert_eq!(db.set("a b", "a", &json!(1)), Err(KvError::InvalidName));
        let big = json!("x".repeat(MAX_VALUE_BYTES));
        assert_eq!(db.set("a", "b", &big), Err(KvError::TooLarge));
    }
}
