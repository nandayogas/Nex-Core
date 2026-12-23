//! Riwayat koneksi per jam dan per IP (Phase 5). Disimpan di SQLite dan dibatasi 7 hari.
//! Hanya menyimpan jumlah request per jam, bukan isi request.

use std::{
    path::Path,
    sync::{
        atomic::{AtomicI64, Ordering},
        Mutex, MutexGuard,
    },
    time::Duration,
};

use rusqlite::{params, Connection};
use serde::Serialize;

const HOUR_MS: i64 = 60 * 60 * 1000;
const RETENTION_MS: i64 = 7 * 24 * HOUR_MS;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS connection_history (
     hour_ms INTEGER NOT NULL,
     ip TEXT NOT NULL,
     requests INTEGER NOT NULL DEFAULT 0,
     PRIMARY KEY (hour_ms, ip)
 );";

#[derive(Debug, Clone, Serialize)]
pub struct HistoryBucket {
    pub hour_ms: i64,
    pub ip: String,
    pub requests: i64,
}

pub struct ConnectionHistory {
    conn: Mutex<Connection>,
    /// Waktu pembersihan terakhir. Pembersihan dijalankan paling sering sekali per jam.
    last_prune_ms: AtomicI64,
}

impl Default for ConnectionHistory {
    fn default() -> Self {
        Self::in_memory().expect("gagal membuat riwayat koneksi in-memory")
    }
}

impl ConnectionHistory {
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
            last_prune_ms: AtomicI64::new(0),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Menambah satu request ke bucket jam ini untuk IP tersebut.
    pub fn record(&self, ip: &str, now_ms: i64) -> rusqlite::Result<()> {
        let hour = now_ms - now_ms.rem_euclid(HOUR_MS);
        let conn = self.conn();
        conn.execute(
            "INSERT INTO connection_history (hour_ms, ip, requests) VALUES (?1, ?2, 1)
             ON CONFLICT(hour_ms, ip) DO UPDATE SET requests = requests + 1",
            params![hour, ip],
        )?;
        let last = self.last_prune_ms.load(Ordering::Relaxed);
        if now_ms - last >= HOUR_MS {
            self.last_prune_ms.store(now_ms, Ordering::Relaxed);
            conn.execute(
                "DELETE FROM connection_history WHERE hour_ms < ?1",
                params![now_ms - RETENTION_MS],
            )?;
        }
        Ok(())
    }

    /// Riwayat terbaru, urut dari jam terbaru.
    pub fn recent(&self, limit: i64) -> rusqlite::Result<Vec<HistoryBucket>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT hour_ms, ip, requests FROM connection_history
             ORDER BY hour_ms DESC, requests DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(HistoryBucket {
                hour_ms: r.get(0)?,
                ip: r.get(1)?,
                requests: r.get(2)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_per_hour_and_ip() {
        let h = ConnectionHistory::in_memory().unwrap();
        let t = 10 * HOUR_MS + 5;
        h.record("10.0.0.2", t).unwrap();
        h.record("10.0.0.2", t + 1000).unwrap();
        h.record("10.0.0.3", t).unwrap();
        let rows = h.recent(10).unwrap();
        assert_eq!(rows.len(), 2);
        let a = rows.iter().find(|r| r.ip == "10.0.0.2").unwrap();
        assert_eq!(a.requests, 2);
        assert_eq!(a.hour_ms, 10 * HOUR_MS);
    }

    #[test]
    fn prunes_older_than_retention() {
        let h = ConnectionHistory::in_memory().unwrap();
        let old = 0;
        h.record("10.0.0.9", old).unwrap();
        let now = RETENTION_MS + 2 * HOUR_MS;
        h.record("10.0.0.8", now).unwrap();
        let rows = h.recent(10).unwrap();
        assert!(rows.iter().all(|r| r.ip != "10.0.0.9"));
    }
}
