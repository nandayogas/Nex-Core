//! Pembatas laju sederhana per IP (fixed window) untuk endpoint yang rawan ditebak:
//! login, setup admin, dan redeem kode pairing (Phase 1, lengkap dengan login lockout).
//!
//! Batas: `MAX_PER_WINDOW` permintaan per `WINDOW_MS` per IP. Status hanya di memori,
//! sehingga direset saat server berhenti. Itu disengaja: tidak ada data yang perlu disimpan.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

pub const WINDOW_MS: i64 = 60_000;
pub const MAX_PER_WINDOW: u32 = 60;
/// Batas jumlah IP yang disimpan. Saat terlampaui, entri yang sudah lewat jendelanya dibuang.
const MAX_TRACKED_IPS: usize = 4096;

struct Bucket {
    start_ms: i64,
    count: u32,
}

static BUCKETS: OnceLock<Mutex<HashMap<String, Bucket>>> = OnceLock::new();

/// `true` jika permintaan dari `ip` pada waktu `now_ms` masih boleh diproses.
pub fn allow(ip: &str, now_ms: i64) -> bool {
    let map = BUCKETS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > MAX_TRACKED_IPS {
        guard.retain(|_, b| now_ms - b.start_ms < WINDOW_MS);
    }
    let bucket = guard.entry(ip.to_string()).or_insert(Bucket {
        start_ms: now_ms,
        count: 0,
    });
    if now_ms - bucket.start_ms >= WINDOW_MS {
        bucket.start_ms = now_ms;
        bucket.count = 0;
    }
    if bucket.count >= MAX_PER_WINDOW {
        return false;
    }
    bucket.count += 1;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_limit_and_resets_after_window() {
        let ip = "10.255.0.1";
        for _ in 0..MAX_PER_WINDOW {
            assert!(allow(ip, 1_000));
        }
        assert!(!allow(ip, 1_500));
        assert!(allow(ip, 1_000 + WINDOW_MS));
    }

    #[test]
    fn limit_is_per_ip() {
        for _ in 0..MAX_PER_WINDOW {
            allow("10.255.0.2", 5_000);
        }
        assert!(!allow("10.255.0.2", 5_000));
        assert!(allow("10.255.0.3", 5_000));
    }
}
