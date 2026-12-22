//! Log request HTTP di memori.
//! Query string sengaja tidak dicatat, supaya token di URL tidak ikut tersimpan.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

const CAPACITY: usize = 200;
const MAX_PATH_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct RequestEntry {
    pub at_ms: u64,
    pub client: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub duration_ms: u64,
}

/// Ringkasan satu IP klien.
#[derive(Debug, Clone, Serialize)]
pub struct ClientInfo {
    pub ip: String,
    pub last_seen_ms: u64,
    pub requests: u32,
}

#[derive(Default)]
pub struct RequestLog {
    entries: Mutex<VecDeque<RequestEntry>>,
}

impl RequestLog {
    pub fn push(&self, client: &str, method: &str, path: &str, status: u16, duration_ms: u64) {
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
            client: client.to_string(),
            method: method.to_string(),
            path: path.chars().take(MAX_PATH_CHARS).collect(),
            status,
            duration_ms,
        });
    }

    /// IP yang mengirim request dalam `window_ms` terakhir. Dihitung dari 200 request terakhir saja.
    pub fn clients(&self, window_ms: u64) -> Vec<ClientInfo> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut map: BTreeMap<String, (u64, u32)> = BTreeMap::new();
        for e in self.recent() {
            if now.saturating_sub(e.at_ms) <= window_ms {
                let entry = map.entry(e.client).or_insert((0, 0));
                entry.0 = entry.0.max(e.at_ms);
                entry.1 += 1;
            }
        }
        map.into_iter()
            .map(|(ip, (last_seen_ms, requests))| ClientInfo {
                ip,
                last_seen_ms,
                requests,
            })
            .collect()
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
            log.push("127.0.0.1", "GET", &format!("/x/{i}"), 200, 1);
        }
        let all = log.recent();
        assert_eq!(all.len(), CAPACITY);
        assert_eq!(all[0].path, "/x/5");
        let clients = log.clients(60_000);
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].requests as usize, CAPACITY);
    }
}
