//! Link unduh sementara untuk satu file. Disimpan di memori: semua link
//! hangus saat aplikasi ditutup.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;

pub const SHARE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SHARES: usize = 100;

struct Share {
    id: u64,
    token: String,
    path: String,
    expires: Instant,
}

/// Data link untuk admin. Token sengaja tidak ikut.
#[derive(Debug, Serialize)]
pub struct ShareInfo {
    pub id: u64,
    pub path: String,
    pub expires_in_secs: u64,
}

#[derive(Default)]
pub struct ShareStore {
    inner: Mutex<(u64, Vec<Share>)>,
}

impl ShareStore {
    fn live(&self) -> MutexGuard<'_, (u64, Vec<Share>)> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        g.1.retain(|s| s.expires > now);
        g
    }

    /// Mengembalikan token baru, atau `None` jika link aktif sudah penuh.
    pub fn create(&self, path: &str, ttl: Duration) -> Option<String> {
        let mut g = self.live();
        if g.1.len() >= MAX_SHARES {
            return None;
        }
        g.0 += 1;
        let id = g.0;
        let token = crate::auth::random_token();
        g.1.push(Share {
            id,
            token: token.clone(),
            path: path.to_string(),
            expires: Instant::now() + ttl,
        });
        Some(token)
    }

    pub fn path_for(&self, token: &str) -> Option<String> {
        self.live().1.iter().find(|s| s.token == token).map(|s| s.path.clone())
    }

    pub fn list(&self) -> Vec<ShareInfo> {
        let now = Instant::now();
        self.live()
            .1
            .iter()
            .map(|s| ShareInfo {
                id: s.id,
                path: s.path.clone(),
                expires_in_secs: s.expires.saturating_duration_since(now).as_secs(),
            })
            .collect()
    }

    pub fn revoke(&self, id: u64) -> bool {
        let mut g = self.live();
        let before = g.1.len();
        g.1.retain(|s| s.id != id);
        g.1.len() != before
    }
}
