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
use serde::Serialize;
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
    /// Perangkat baru sudah dicatat, tapi belum disetujui dari HP server.
    DevicePending,
    /// Perangkat sudah pernah disetujui lalu dicabut.
    DeviceRevoked,
    /// Header `X-Device-Id` tidak ada atau formatnya salah.
    DeviceInvalid,
    /// Jumlah perangkat yang tercatat sudah mencapai batas.
    TooManyDevices,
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

pub(crate) fn random_token() -> String {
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
             );
             CREATE TABLE IF NOT EXISTS api_tokens (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 token_hash TEXT NOT NULL UNIQUE,
                 created_ms INTEGER NOT NULL,
                 expires_ms INTEGER NOT NULL,
                 revoked INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS devices (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 key_hash TEXT NOT NULL UNIQUE,
                 name TEXT NOT NULL,
                 status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'revoked')),
                 first_seen_ms INTEGER NOT NULL,
                 last_seen_ms INTEGER NOT NULL,
                 last_ip TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS auth_settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        ensure_session_device_column(&conn)?;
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
        self.verify_password(password, client)?;
        self.issue_session(None)
    }

    /// Memeriksa password dan batas percobaan per klien. Tidak membuat sesi.
    fn verify_password(&self, password: &str, client: &str) -> Result<(), AuthError> {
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
        Ok(())
    }

    /// Membuat sesi baru. `device_id` kosong untuk login dari HP server.
    fn issue_session(&self, device_id: Option<i64>) -> Result<String, AuthError> {
        let now = now_ms();
        let token = random_token();
        let conn = self.conn();
        // Bersihkan sesi yang sudah dicabut atau kedaluwarsa, supaya tabel tidak terus membesar.
        conn.execute(
            "DELETE FROM sessions WHERE revoked = 1 OR expires_ms <= ?1",
            params![now],
        )
        .map_err(internal)?;
        conn.execute(
            "INSERT INTO sessions (token_hash, expires_ms, revoked, device_id) VALUES (?1, ?2, 0, ?3)",
            params![sha256_hex(&token), now + SESSION_TTL_MS, device_id],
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

// ---------- Kelola sesi ----------

const SESSION_ID_LEN: usize = 12;

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    /// Potongan awal hash token. Bukan token, jadi aman ditampilkan.
    pub id: String,
    pub expires_ms: i64,
    pub current: bool,
}

impl AuthStore {
    pub fn list_sessions(&self, current_token: &str) -> Result<Vec<SessionInfo>, AuthError> {
        let current = sha256_hex(current_token);
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT token_hash, expires_ms FROM sessions
                 WHERE revoked = 0 AND expires_ms > ?1 ORDER BY expires_ms",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![now_ms()], |r| {
                let hash: String = r.get(0)?;
                Ok(SessionInfo {
                    id: hash.chars().take(SESSION_ID_LEN).collect(),
                    expires_ms: r.get(1)?,
                    current: hash == current,
                })
            })
            .map_err(internal)?;
        let list = rows.collect::<Result<Vec<_>, _>>().map_err(internal);
        list
    }

    pub fn revoke_session(&self, id: &str) -> Result<bool, AuthError> {
        if id.len() != SESSION_ID_LEN || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(false);
        }
        let conn = self.conn();
        let n = conn
            .execute(
                "UPDATE sessions SET revoked = 1 WHERE substr(token_hash, 1, 12) = ?1 AND revoked = 0",
                params![id],
            )
            .map_err(internal)?;
        Ok(n > 0)
    }

    pub fn revoke_other_sessions(&self, current_token: &str) -> Result<usize, AuthError> {
        let conn = self.conn();
        conn.execute(
            "UPDATE sessions SET revoked = 1 WHERE token_hash <> ?1 AND revoked = 0",
            params![sha256_hex(current_token)],
        )
        .map_err(internal)
    }
}

// ---------- API token (baca saja) ----------

pub const API_TOKEN_PREFIX: &str = "nex_";
const MAX_API_TOKENS: i64 = 20;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, PartialEq, Eq)]
pub enum TokenError {
    InvalidName,
    InvalidDays,
    TooMany,
    Internal(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiTokenInfo {
    pub id: i64,
    pub name: String,
    pub created_ms: i64,
    pub expires_ms: i64,
}

fn token_internal(e: rusqlite::Error) -> TokenError {
    TokenError::Internal(e.to_string())
}

impl AuthStore {
    /// Membuat token baru. Token asli hanya dikembalikan sekali; database menyimpan hash-nya.
    pub fn create_api_token(&self, name: &str, days: u32) -> Result<(i64, String), TokenError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(|c| c.is_control()) {
            return Err(TokenError::InvalidName);
        }
        if days == 0 || days > 365 {
            return Err(TokenError::InvalidDays);
        }
        let now = now_ms();
        let conn = self.conn();
        conn.execute(
            "DELETE FROM api_tokens WHERE revoked = 1 OR expires_ms <= ?1",
            params![now],
        )
        .map_err(token_internal)?;
        let active: i64 = conn
            .query_row("SELECT COUNT(*) FROM api_tokens", [], |r| r.get(0))
            .map_err(token_internal)?;
        if active >= MAX_API_TOKENS {
            return Err(TokenError::TooMany);
        }
        let token = format!("{API_TOKEN_PREFIX}{}", random_token());
        conn.execute(
            "INSERT INTO api_tokens (name, token_hash, created_ms, expires_ms, revoked)
             VALUES (?1, ?2, ?3, ?4, 0)",
            params![name, sha256_hex(&token), now, now + i64::from(days) * DAY_MS],
        )
        .map_err(token_internal)?;
        Ok((conn.last_insert_rowid(), token))
    }

    pub fn list_api_tokens(&self) -> Result<Vec<ApiTokenInfo>, TokenError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, created_ms, expires_ms FROM api_tokens
                 WHERE revoked = 0 AND expires_ms > ?1 ORDER BY id",
            )
            .map_err(token_internal)?;
        let rows = stmt
            .query_map(params![now_ms()], |r| {
                Ok(ApiTokenInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_ms: r.get(2)?,
                    expires_ms: r.get(3)?,
                })
            })
            .map_err(token_internal)?;
        let list = rows.collect::<Result<Vec<_>, _>>().map_err(token_internal);
        list
    }

    pub fn revoke_api_token(&self, id: i64) -> Result<bool, TokenError> {
        let conn = self.conn();
        let changed = conn
            .execute(
                "UPDATE api_tokens SET revoked = 1 WHERE id = ?1 AND revoked = 0",
                params![id],
            )
            .map_err(token_internal)?;
        Ok(changed > 0)
    }

    pub fn validate_api_token(&self, token: &str) -> bool {
        if !token.starts_with(API_TOKEN_PREFIX) {
            return false;
        }
        let conn = self.conn();
        let found: Option<i64> = conn
            .query_row(
                "SELECT id FROM api_tokens WHERE token_hash = ?1 AND revoked = 0 AND expires_ms > ?2",
                params![sha256_hex(token), now_ms()],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        found.is_some()
    }
}

// ---------- Otorisasi perangkat ----------
//
// Perangkat lain di LAN harus disetujui dari HP server sebelum bisa login. Login dari HP server
// sendiri (loopback atau IP bind) tidak memakai aturan ini. Yang dipakai sebagai identitas adalah
// `X-Device-Id` dari klien, bukan IP, karena IP bisa berubah.

/// Panjang minimum ID perangkat yang dikirim klien.
pub const DEVICE_KEY_MIN_LEN: usize = 16;
const DEVICE_KEY_MAX_LEN: usize = 128;
const DEVICE_NAME_MAX_CHARS: usize = 40;
/// Batas jumlah perangkat yang tercatat, termasuk yang masih menunggu persetujuan.
const MAX_DEVICES: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    Pending,
    Approved,
    Revoked,
}

impl DeviceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Revoked => "revoked",
        }
    }

    fn parse(s: &str) -> Result<Self, AuthError> {
        match s {
            "pending" => Ok(Self::Pending),
            "approved" => Ok(Self::Approved),
            "revoked" => Ok(Self::Revoked),
            other => Err(AuthError::Internal(format!(
                "status perangkat tidak dikenal: {other}"
            ))),
        }
    }
}

/// Data perangkat untuk ditampilkan. ID perangkat asli tidak pernah dikirim, hanya hash-nya di database.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
    pub last_ip: String,
}

/// Kunci perangkat hanya boleh huruf, angka, `-` dan `_`, dengan panjang yang wajar.
fn validate_device_key(key: &str) -> Result<(), AuthError> {
    let ok = (DEVICE_KEY_MIN_LEN..=DEVICE_KEY_MAX_LEN).contains(&key.len())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AuthError::DeviceInvalid)
    }
}

/// Nama perangkat untuk ditampilkan: tanpa karakter kontrol, maksimal 40 karakter.
fn clean_device_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(DEVICE_NAME_MAX_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Perangkat tanpa nama".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Database lama belum punya kolom `device_id` di sessions. Kolom ditambahkan sekali saja.
/// Sesi lama tanpa device_id tetap berlaku sampai kedaluwarsa.
fn ensure_session_device_column(conn: &Connection) -> rusqlite::Result<()> {
    let present: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'device_id'",
        [],
        |r| r.get(0),
    )?;
    if present == 0 {
        conn.execute_batch("ALTER TABLE sessions ADD COLUMN device_id INTEGER")?;
    }
    Ok(())
}

impl AuthStore {
    /// Login dari perangkat lain di LAN. Urutannya: password dicek dulu (dengan batas percobaan),
    /// baru status perangkat. Dengan begitu perangkat yang tidak tahu password tidak bisa
    /// mendaftar sebagai perangkat, dan perangkat baru tidak mendapat sesi sebelum disetujui.
    pub fn login_device(
        &self,
        password: &str,
        client: &str,
        device_key: &str,
        device_name: &str,
    ) -> Result<String, AuthError> {
        validate_device_key(device_key)?;
        self.verify_password(password, client)?;
        let (id, mut status) = self.register_device(device_key, device_name, client)?;
        // Jika persetujuan dimatikan, perangkat yang menunggu langsung disetujui.
        // Perangkat yang sudah dicabut tetap diblokir.
        if status == DeviceStatus::Pending && !self.device_approval_required()? {
            self.set_device_status(id, DeviceStatus::Approved)?;
            status = DeviceStatus::Approved;
        }
        match status {
            DeviceStatus::Approved => self.issue_session(Some(id)),
            DeviceStatus::Pending => Err(AuthError::DevicePending),
            DeviceStatus::Revoked => Err(AuthError::DeviceRevoked),
        }
    }

    /// Mencatat perangkat yang dikenal, atau membuat catatan baru dengan status menunggu.
    fn register_device(
        &self,
        key: &str,
        name: &str,
        ip: &str,
    ) -> Result<(i64, DeviceStatus), AuthError> {
        let key_hash = sha256_hex(key);
        let now = now_ms();
        let conn = self.conn();
        let existing: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, status FROM devices WHERE key_hash = ?1",
                params![key_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?;
        if let Some((id, status)) = existing {
            conn.execute(
                "UPDATE devices SET last_seen_ms = ?1, last_ip = ?2 WHERE id = ?3",
                params![now, ip, id],
            )
            .map_err(internal)?;
            return Ok((id, DeviceStatus::parse(&status)?));
        }

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM devices", [], |r| r.get(0))
            .map_err(internal)?;
        if count >= MAX_DEVICES {
            return Err(AuthError::TooManyDevices);
        }
        conn.execute(
            "INSERT INTO devices (key_hash, name, status, first_seen_ms, last_seen_ms, last_ip)
             VALUES (?1, ?2, 'pending', ?3, ?3, ?4)",
            params![key_hash, clean_device_name(name), now, ip],
        )
        .map_err(internal)?;
        Ok((conn.last_insert_rowid(), DeviceStatus::Pending))
    }

    pub fn list_devices(&self) -> Result<Vec<DeviceInfo>, AuthError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, status, first_seen_ms, last_seen_ms, last_ip
                 FROM devices ORDER BY last_seen_ms DESC",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DeviceInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    status: r.get(2)?,
                    first_seen_ms: r.get(3)?,
                    last_seen_ms: r.get(4)?,
                    last_ip: r.get(5)?,
                })
            })
            .map_err(internal)?;
        let list = rows.collect::<Result<Vec<_>, _>>().map_err(internal);
        list
    }

    /// Menyetujui atau mencabut perangkat. Mencabut juga menutup semua sesi milik perangkat itu.
    /// Mengembalikan `false` jika ID tidak ada.
    pub fn set_device_status(&self, id: i64, status: DeviceStatus) -> Result<bool, AuthError> {
        let conn = self.conn();
        let changed = conn
            .execute(
                "UPDATE devices SET status = ?1 WHERE id = ?2",
                params![status.as_str(), id],
            )
            .map_err(internal)?;
        if changed > 0 && status == DeviceStatus::Revoked {
            conn.execute(
                "UPDATE sessions SET revoked = 1 WHERE device_id = ?1",
                params![id],
            )
            .map_err(internal)?;
        }
        Ok(changed > 0)
    }

    /// Apakah perangkat baru harus disetujui dulu. Nilai awal: wajib, supaya perilaku aman.
    pub fn device_approval_required(&self) -> Result<bool, AuthError> {
        let conn = self.conn();
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM auth_settings WHERE key = 'device_approval'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        Ok(value.as_deref() != Some("off"))
    }

    pub fn set_device_approval_required(&self, required: bool) -> Result<(), AuthError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO auth_settings (key, value) VALUES ('device_approval', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![if required { "on" } else { "off" }],
        )
        .map_err(internal)?;
        Ok(())
    }
}
