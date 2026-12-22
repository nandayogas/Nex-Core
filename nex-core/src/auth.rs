//! Autentikasi admin.
//! - Password hanya disimpan sebagai hash argon2, tidak pernah plaintext.
//! - Sesi memakai token acak 32 byte. Di database hanya SHA-256 dari token yang disimpan.
//! - Sesi punya masa berlaku dan bisa dicabut (logout).
//! - Setelah 5 percobaan password salah, login dikunci sementara selama 60 detik.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use argon2::{
    password_hash::{
        rand_core::{OsRng, RngCore},
        PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
    },
    Argon2,
};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

pub const SESSION_TTL_SECS: u64 = 12 * 60 * 60;
const SESSION_TTL_MS: i64 = (SESSION_TTL_SECS as i64) * 1000;
const MIN_PASSWORD_LEN: usize = 8;
const MAX_FAILURES: u32 = 5;
const LOCK_MS: i64 = 60 * 1000;

#[derive(Debug, PartialEq, Eq)]
pub enum AuthError {
    AlreadySetup,
    NotSetup,
    WeakPassword,
    WrongPassword,
    Locked { retry_after_secs: u64 },
    Internal(String),
}

struct Failures {
    count: u32,
    locked_until_ms: i64,
}

/// Batas jumlah klien yang dilacak. Saat penuh, catatan dibersihkan agar memori tetap kecil.
const MAX_TRACKED_CLIENTS: usize = 4096;

pub struct AuthStore {
    conn: Mutex<Connection>,
    /// Percobaan gagal per klien (kunci: IP peer). Satu klien yang terkunci
    /// tidak mengunci klien lain.
    failures: Mutex<HashMap<String, Failures>>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn sha256_hex(input: &str) -> String {
    Sha256::digest(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn random_token() -> String {
    let mut buf = [0u8; 32];
    OsRng.fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn internal(e: rusqlite::Error) -> AuthError {
    AuthError::Internal(e.to_string())
}

impl AuthStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS admin (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 hash TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
                 token_hash TEXT PRIMARY KEY,
                 expires_ms INTEGER NOT NULL,
                 revoked INTEGER NOT NULL DEFAULT 0
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
            failures: Mutex::new(HashMap::new()),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn failures(&self) -> MutexGuard<'_, HashMap<String, Failures>> {
        self.failures.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_setup(&self) -> Result<bool, AuthError> {
        let conn = self.conn();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM admin", [], |r| r.get(0))
            .map_err(internal)?;
        Ok(n > 0)
    }

    /// Membuat password admin pertama. Hanya bisa dilakukan sekali.
    pub fn setup(&self, password: &str) -> Result<(), AuthError> {
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err(AuthError::WeakPassword);
        }
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| AuthError::Internal(e.to_string()))?
            .to_string();

        let conn = self.conn();
        let changed = conn
            .execute(
                "INSERT OR IGNORE INTO admin (id, hash) VALUES (1, ?1)",
                params![hash],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(AuthError::AlreadySetup)
        } else {
            Ok(())
        }
    }

    /// Login dari klien lokal tanpa identitas peer (dipakai tes dan pemanggilan internal).
    pub fn login(&self, password: &str) -> Result<String, AuthError> {
        self.login_from(password, "local")
    }

    /// Login dengan batas percobaan per klien. `client` biasanya IP peer.
    /// Mengembalikan token sesi baru jika password benar.
    pub fn login_from(&self, password: &str, client: &str) -> Result<String, AuthError> {
        let now = now_ms();
        {
            let mut map = self.failures();
            // Buang catatan yang sudah tidak punya arti: tanpa gagal dan tidak sedang terkunci.
            map.retain(|_, f| f.count > 0 || now < f.locked_until_ms);
            if let Some(f) = map.get(client) {
                if now < f.locked_until_ms {
                    let secs = ((f.locked_until_ms - now) as u64).div_ceil(1000);
                    return Err(AuthError::Locked {
                        retry_after_secs: secs,
                    });
                }
            }
        }

        let stored: Option<String> = {
            let conn = self.conn();
            conn.query_row("SELECT hash FROM admin WHERE id = 1", [], |r| r.get(0))
                .optional()
                .map_err(internal)?
        };
        let hash = stored.ok_or(AuthError::NotSetup)?;
        let parsed = PasswordHash::new(&hash).map_err(|e| AuthError::Internal(e.to_string()))?;
        let ok = Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();

        {
            let mut map = self.failures();
            if !ok {
                if map.len() >= MAX_TRACKED_CLIENTS && !map.contains_key(client) {
                    map.clear();
                }
                let f = map.entry(client.to_string()).or_insert(Failures {
                    count: 0,
                    locked_until_ms: 0,
                });
                f.count += 1;
                if f.count >= MAX_FAILURES {
                    f.count = 0;
                    f.locked_until_ms = now + LOCK_MS;
                }
                return Err(AuthError::WrongPassword);
            }
            map.remove(client);
        }

        let token = random_token();
        let conn = self.conn();
        // Bersihkan sesi yang sudah dicabut atau kedaluwarsa, supaya tabel tidak terus membesar.
        conn.execute(
            "DELETE FROM sessions WHERE revoked = 1 OR expires_ms <= ?1",
            params![now],
        )
        .map_err(internal)?;
        conn.execute(
            "INSERT INTO sessions (token_hash, expires_ms, revoked) VALUES (?1, ?2, 0)",
            params![sha256_hex(&token), now + SESSION_TTL_MS],
        )
        .map_err(internal)?;
        Ok(token)
    }

    /// Sesi valid: belum dicabut dan belum kedaluwarsa.
    pub fn validate(&self, token: &str) -> bool {
        let conn = self.conn();
        let row: Option<(i64, i64)> = conn
            .query_row(
                "SELECT expires_ms, revoked FROM sessions WHERE token_hash = ?1",
                params![sha256_hex(token)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap_or(None);
        matches!(row, Some((expires, revoked)) if revoked == 0 && expires > now_ms())
    }

    pub fn logout(&self, token: &str) -> Result<(), AuthError> {
        let conn = self.conn();
        conn.execute(
            "UPDATE sessions SET revoked = 1 WHERE token_hash = ?1",
            params![sha256_hex(token)],
        )
        .map_err(internal)?;
        Ok(())
    }
}
