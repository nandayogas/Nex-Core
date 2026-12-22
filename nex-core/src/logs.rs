use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::db::LogStore;

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub ts_ms: u128,
    pub level: String,
    pub message: String,
}

/// Buffer log dalam memori dengan kapasitas tetap.
/// Jika `store` ada, setiap entri juga disimpan ke SQLite, dan riwayat
/// lama dimuat ulang saat buffer dibuat.
pub struct LogBuffer {
    cap: usize,
    entries: Mutex<VecDeque<LogEntry>>,
    store: Option<Arc<LogStore>>,
}

impl LogBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            cap,
            entries: Mutex::new(VecDeque::with_capacity(cap)),
            store: None,
        }
    }

    pub fn with_store(cap: usize, store: Arc<LogStore>) -> Self {
        let mut entries = VecDeque::with_capacity(cap);
        match store.recent(cap) {
            Ok(old) => entries.extend(old),
            Err(e) => tracing::warn!(error = %e, "gagal memuat riwayat log dari database"),
        }
        Self {
            cap,
            entries: Mutex::new(entries),
            store: Some(store),
        }
    }

    pub fn push(&self, level: &str, message: impl Into<String>) {
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let entry = LogEntry {
            ts_ms,
            level: level.to_string(),
            message: message.into(),
        };

        // Kegagalan tulis ke database tidak boleh menghentikan server.
        if let Some(store) = &self.store {
            if let Err(e) = store.insert(&entry) {
                tracing::warn!(error = %e, "gagal menyimpan log ke database");
            }
        }

        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() == self.cap {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    /// Mengembalikan maksimal `limit` entri terbaru, urut dari yang lama ke baru.
    pub fn recent(&self, limit: usize) -> Vec<LogEntry> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let start = entries.len().saturating_sub(limit);
        entries.iter().skip(start).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_keeps_only_latest_entries() {
        let b = LogBuffer::new(2);
        b.push("INFO", "a");
        b.push("INFO", "b");
        b.push("INFO", "c");

        let r = b.recent(10);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].message, "b");
        assert_eq!(r[1].message, "c");
    }
}
