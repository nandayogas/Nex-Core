//! Log request HTTP di memori.
//! Query string sengaja tidak dicatat, supaya token di URL tidak ikut tersimpan.

use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

const CAPACITY: usize = 200;
const MAX_PATH_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct RequestEntry {
    pub at_ms: u64,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub duration_ms: u64,
}

#[derive(Default)]
pub struct RequestLog {
    entries: Mutex<VecDeque<RequestEntry>>,
}

impl RequestLog {
    pub fn push(&self, method: &str, path: &str, status: u16, duration_ms: u64) {
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= CAPACITY {
            entries.pop_front();
        }
        entries.push_back(RequestEntry {
            at_ms,
            method: method.to_string(),
            path: path.chars().take(MAX_PATH_CHARS).collect(),
            status,
            duration_ms,
        });
    }

    /// Urut dari lama ke baru.
    pub fn recent(&self) -> Vec<RequestEntry> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_newest_entries() {
        let log = RequestLog::default();
        for i in 0..(CAPACITY + 5) {
            log.push("GET", &format!("/x/{i}"), 200, 1);
        }
        let all = log.recent();
        assert_eq!(all.len(), CAPACITY);
        assert_eq!(all[0].path, "/x/5");
    }
}
