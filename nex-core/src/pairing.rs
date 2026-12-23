//! Kode pairing untuk menghubungkan NEX lain (Phase 5). Hanya satu kode aktif.
//! Kode berlaku `CODE_TTL`, dan dibatalkan setelah `MAX_ATTEMPTS` kali salah.
//! Kode disimpan sebagai hash SHA-256 dan hanya hidup di memori.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::photos::hex;
use sha2::{Digest, Sha256};

pub const CODE_TTL: Duration = Duration::from_secs(120);
pub const MAX_ATTEMPTS: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum PairError {
    NoCode,
    Expired,
    Wrong,
}

struct Pending {
    code_hash: String,
    expires: Instant,
    attempts: u32,
}

#[derive(Default)]
pub struct PairingStore {
    inner: Mutex<Option<Pending>>,
}

fn hash_code(code: &str) -> String {
    hex(&Sha256::digest(code.as_bytes()))
}

/// Kode 6 digit dari sumber acak. Kesalahan pembulatan modulo tidak berarti di sini.
fn new_code() -> String {
    let tok = crate::auth::random_token();
    let n = u64::from_str_radix(&tok[..12], 16).unwrap_or(0);
    format!("{:06}", n % 1_000_000)
}

impl PairingStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Pending>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Membuat kode baru dan menggantikan kode lama. Mengembalikan (kode, sisa detik).
    pub fn start(&self) -> (String, u64) {
        let code = new_code();
        *self.lock() = Some(Pending {
            code_hash: hash_code(&code),
            expires: Instant::now() + CODE_TTL,
            attempts: 0,
        });
        (code, CODE_TTL.as_secs())
    }

    /// Memeriksa kode dari NEX lain. Kode yang benar langsung dipakai dan dihapus.
    pub fn redeem(&self, code: &str) -> Result<(), PairError> {
        let mut g = self.lock();
        let Some(p) = g.as_mut() else {
            return Err(PairError::NoCode);
        };
        if Instant::now() >= p.expires {
            *g = None;
            return Err(PairError::Expired);
        }
        if hash_code(code.trim()) == p.code_hash {
            *g = None;
            return Ok(());
        }
        p.attempts += 1;
        if p.attempts >= MAX_ATTEMPTS {
            *g = None;
        }
        Err(PairError::Wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_code_works_once() {
        let s = PairingStore::default();
        let (code, secs) = s.start();
        assert_eq!(secs, 120);
        assert_eq!(code.len(), 6);
        assert_eq!(s.redeem(&code), Ok(()));
        assert_eq!(s.redeem(&code), Err(PairError::NoCode));
    }

    #[test]
    fn wrong_codes_burn_the_pairing() {
        let s = PairingStore::default();
        let (code, _) = s.start();
        let wrong = if code == "000000" { "111111" } else { "000000" };
        for _ in 0..(MAX_ATTEMPTS - 1) {
            assert_eq!(s.redeem(wrong), Err(PairError::Wrong));
        }
        // Percobaan terakhir juga gagal, lalu kode dibatalkan, termasuk kode yang benar.
        assert_eq!(s.redeem(wrong), Err(PairError::Wrong));
        assert_eq!(s.redeem(&code), Err(PairError::NoCode));
    }
}
