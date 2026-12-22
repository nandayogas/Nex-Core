//! Penyimpanan log ke SQLite (bundled, tanpa pustaka sistem).
//! Dipakai rusqlite, bukan SQLx, karena SQLx menarik dependensi jauh lebih
//! banyak dan build di HP (Termux) jauh lebih berat.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use rusqlite::{params, Connection};

use crate::logs::LogEntry;

/// Batas jumlah baris log di database. Entri lama dihapus otomatis.
const MAX_ROWS: i64 = 10_000;

pub struct LogStore {
    conn: Mutex<Connection>,
}

impl LogStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS logs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts_ms INTEGER NOT NULL,
                 level TEXT NOT NULL,
                 message TEXT NOT NULL
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn insert(&self, entry: &LogEntry) -> rusqlite::Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO logs (ts_ms, level, message) VALUES (?1, ?2, ?3)",
            params![entry.ts_ms as i64, entry.level, entry.message],
        )?;
        conn.execute(
            "DELETE FROM logs WHERE id <= (SELECT MAX(id) FROM logs) - ?1",
            params![MAX_ROWS],
        )?;
        Ok(())
    }

    /// Maksimal `limit` entri terbaru, urut dari yang lama ke baru.
    pub fn recent(&self, limit: usize) -> rusqlite::Result<Vec<LogEntry>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT ts_ms, level, message FROM
                 (SELECT ts_ms, level, message, id FROM logs ORDER BY id DESC LIMIT ?1)
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(LogEntry {
                ts_ms: r.get::<_, i64>(0)? as u128,
                level: r.get(1)?,
                message: r.get(2)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_then_read_back() {
        let path = std::env::temp_dir().join(format!("nex-db-unit-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let store = LogStore::open(&path).unwrap();
        store
            .insert(&LogEntry {
                ts_ms: 42,
                level: "INFO".to_string(),
                message: "halo".to_string(),
            })
            .unwrap();

        let rows = store.recent(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].message, "halo");
        let _ = std::fs::remove_file(&path);
    }
}
