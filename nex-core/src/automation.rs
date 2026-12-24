//! Otomatisasi (Fase 8): jadwal dan webhook.
//! Aksi yang diizinkan hanya `backup` dan `restart_app`. Tidak ada perintah shell.
//! Password backup terjadwal disimpan di database (keputusan pemilik).
//! Rahasia webhook hanya disimpan dalam bentuk hash SHA-256.

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const MAX_AUTOMATIONS: i64 = 20;
pub const MIN_INTERVAL_S: i64 = 300;
pub const MAX_RUNS: i64 = 100;
const MAX_NAME_CHARS: usize = 60;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS automations (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     name TEXT NOT NULL,
     kind TEXT NOT NULL,
     action TEXT NOT NULL,
     target TEXT NOT NULL DEFAULT '',
     interval_s INTEGER NOT NULL DEFAULT 0,
     enabled INTEGER NOT NULL DEFAULT 1,
     secret_hash TEXT,
     last_run_ms INTEGER NOT NULL DEFAULT 0,
     last_status TEXT NOT NULL DEFAULT '',
     created_ms INTEGER NOT NULL
 );
 CREATE TABLE IF NOT EXISTS automation_runs (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     automation_id INTEGER NOT NULL,
     ran_ms INTEGER NOT NULL,
     trigger TEXT NOT NULL,
     ok INTEGER NOT NULL,
     message TEXT NOT NULL
 );
 CREATE TABLE IF NOT EXISTS automation_settings (
     id INTEGER PRIMARY KEY CHECK (id = 1),
     backup_password TEXT NOT NULL
 );";

const SELECT_AUTOMATION: &str = "SELECT id, name, kind, action, target, interval_s, enabled,
     secret_hash IS NOT NULL, last_run_ms, last_status FROM automations";

#[derive(Debug, PartialEq, Eq)]
pub enum AutoError {
    Full,
    Invalid(&'static str),
    NotFound,
    Db(String),
}

impl From<rusqlite::Error> for AutoError {
    fn from(e: rusqlite::Error) -> Self {
        AutoError::Db(e.to_string())
    }
}

/// Otomatisasi tanpa rahasia. Aman dikirim ke klien.
#[derive(Debug, Clone, Serialize)]
pub struct Automation {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub action: String,
    pub target: String,
    pub interval_s: i64,
    pub enabled: bool,
    pub has_secret: bool,
    pub last_run_ms: i64,
    pub last_status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub id: i64,
    pub automation_id: i64,
    pub ran_ms: i64,
    pub trigger: String,
    pub ok: bool,
    pub message: String,
}

pub struct NewAutomation {
    pub name: String,
    pub kind: String,
    pub action: String,
    pub target: String,
    pub interval_s: i64,
    pub secret_hash: Option<String>,
}

/// Jadwal jatuh tempo jika intervalnya minimal 5 menit dan sudah lewat sejak jalan terakhir.
pub fn is_due(last_run_ms: i64, interval_s: i64, now_ms: i64) -> bool {
    interval_s >= MIN_INTERVAL_S && now_ms - last_run_ms >= interval_s * 1000
}

pub fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    crate::photos::hex(&h.finalize())
}

/// Memeriksa isian sebelum disimpan. Target hanya berarti untuk `restart_app`.
pub fn validate_new(
    name: &str,
    kind: &str,
    action: &str,
    target: &str,
    interval_s: i64,
) -> Result<(), AutoError> {
    let n = name.trim().chars().count();
    if n == 0 || n > MAX_NAME_CHARS {
        return Err(AutoError::Invalid("nama harus 1 sampai 60 karakter"));
    }
    if !matches!(kind, "schedule" | "webhook") {
        return Err(AutoError::Invalid("jenis harus schedule atau webhook"));
    }
    match action {
        "backup" => {}
        "restart_app" => {
            let ok = crate::services::ServiceId::from_key(target).is_some_and(|s| s.toggleable());
            if !ok {
                return Err(AutoError::Invalid("target harus aplikasi yang bisa dimatikan"));
            }
        }
        _ => return Err(AutoError::Invalid("aksi harus backup atau restart_app")),
    }
    if kind == "schedule" && interval_s < MIN_INTERVAL_S {
        return Err(AutoError::Invalid("interval minimal 5 menit"));
    }
    Ok(())
}

fn row_to_automation(r: &rusqlite::Row<'_>) -> rusqlite::Result<Automation> {
    Ok(Automation {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        action: r.get(3)?,
        target: r.get(4)?,
        interval_s: r.get(5)?,
        enabled: r.get::<_, i64>(6)? != 0,
        has_secret: r.get::<_, i64>(7)? != 0,
        last_run_ms: r.get(8)?,
        last_status: r.get(9)?,
    })
}

pub struct AutomationStore {
    conn: Mutex<Connection>,
}

impl AutomationStore {
    pub fn open(path: impl AsRef<std::path::Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn create(&self, new: NewAutomation, now_ms: i64) -> Result<i64, AutoError> {
        let conn = self.conn();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM automations", [], |r| r.get(0))?;
        if count >= MAX_AUTOMATIONS {
            return Err(AutoError::Full);
        }
        // Waktu jalan terakhir diisi sekarang, jadi jadwal baru jalan setelah satu interval.
        conn.execute(
            "INSERT INTO automations
                 (name, kind, action, target, interval_s, enabled, secret_hash, last_run_ms, last_status, created_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, '', ?7)",
            params![
                new.name,
                new.kind,
                new.action,
                new.target,
                new.interval_s,
                new.secret_hash,
                now_ms
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list(&self) -> rusqlite::Result<Vec<Automation>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{SELECT_AUTOMATION} ORDER BY id"))?;
        let rows = stmt.query_map([], row_to_automation)?;
        rows.collect()
    }

    pub fn get(&self, id: i64) -> rusqlite::Result<Option<Automation>> {
        self.conn()
            .query_row(
                &format!("{SELECT_AUTOMATION} WHERE id = ?1"),
                params![id],
                row_to_automation,
            )
            .optional()
    }

    /// Hash rahasia webhook. `None` jika otomatisasi tidak punya rahasia.
    pub fn secret_hash(&self, id: i64) -> rusqlite::Result<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT secret_hash FROM automations WHERE id = ?1",
                params![id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    pub fn set_enabled(&self, id: i64, enabled: bool) -> Result<(), AutoError> {
        let n = self.conn().execute(
            "UPDATE automations SET enabled = ?2 WHERE id = ?1",
            params![id, enabled as i64],
        )?;
        if n == 0 {
            Err(AutoError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Menghapus otomatisasi beserta riwayat jalannya. Data backup di folder tidak ikut dihapus.
    pub fn delete(&self, id: i64) -> Result<(), AutoError> {
        let conn = self.conn();
        conn.execute("DELETE FROM automation_runs WHERE automation_id = ?1", params![id])?;
        let n = conn.execute("DELETE FROM automations WHERE id = ?1", params![id])?;
        if n == 0 {
            Err(AutoError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Jadwal yang aktif dan sudah jatuh tempo.
    pub fn due(&self, now_ms: i64) -> rusqlite::Result<Vec<Automation>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|a| a.enabled && a.kind == "schedule" && is_due(a.last_run_ms, a.interval_s, now_ms))
            .collect())
    }

    /// Mencatat satu kali jalan dan menyimpan hanya `MAX_RUNS` riwayat terbaru.
    pub fn record_run(
        &self,
        automation_id: i64,
        trigger: &str,
        ok: bool,
        message: &str,
        now_ms: i64,
    ) -> rusqlite::Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO automation_runs (automation_id, ran_ms, trigger, ok, message)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![automation_id, now_ms, trigger, ok as i64, message],
        )?;
        tx.execute(
            "UPDATE automations SET last_run_ms = ?2, last_status = ?3 WHERE id = ?1",
            params![automation_id, now_ms, if ok { "ok" } else { "gagal" }],
        )?;
        tx.execute(
            "DELETE FROM automation_runs WHERE id NOT IN
                 (SELECT id FROM automation_runs ORDER BY id DESC LIMIT ?1)",
            params![MAX_RUNS],
        )?;
        tx.commit()
    }

    pub fn runs(&self) -> rusqlite::Result<Vec<Run>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, automation_id, ran_ms, trigger, ok, message
             FROM automation_runs ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![MAX_RUNS], |r| {
            Ok(Run {
                id: r.get(0)?,
                automation_id: r.get(1)?,
                ran_ms: r.get(2)?,
                trigger: r.get(3)?,
                ok: r.get::<_, i64>(4)? != 0,
                message: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn set_backup_password(&self, password: &str) -> rusqlite::Result<()> {
        self.conn().execute(
            "INSERT INTO automation_settings (id, backup_password) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET backup_password = excluded.backup_password",
            params![password],
        )?;
        Ok(())
    }

    /// Password backup terjadwal. Tidak pernah dikirim ke klien.
    pub fn backup_password(&self) -> rusqlite::Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT backup_password FROM automation_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_needs_minimum_interval_and_elapsed_time() {
        assert!(is_due(0, 300, 300_000));
        assert!(!is_due(0, 300, 299_999));
        assert!(!is_due(0, 60, 1_000_000), "interval di bawah 5 menit tidak pernah jatuh tempo");
    }

    #[test]
    fn validate_rejects_unknown_actions_and_core_targets() {
        assert!(validate_new("Backup", "schedule", "backup", "", 300).is_ok());
        assert!(validate_new("Restart", "webhook", "restart_app", "media_server", 0).is_ok());
        assert!(validate_new("x", "schedule", "shell", "", 300).is_err());
        assert!(validate_new("x", "webhook", "restart_app", "web_server", 0).is_err());
        assert!(validate_new("x", "webhook", "restart_app", "tidak_ada", 0).is_err());
        assert!(validate_new("x", "schedule", "backup", "", 60).is_err());
        assert!(validate_new("   ", "schedule", "backup", "", 300).is_err());
    }

    #[test]
    fn secret_is_stored_only_as_hash() {
        let h = sha256_hex("rahasia");
        assert_eq!(h.len(), 64);
        assert_ne!(h, "rahasia");
    }

    #[test]
    fn run_history_is_capped() {
        let store = AutomationStore::in_memory().unwrap();
        let id = store
            .create(
                NewAutomation {
                    name: "Backup".into(),
                    kind: "schedule".into(),
                    action: "backup".into(),
                    target: String::new(),
                    interval_s: 300,
                    secret_hash: None,
                },
                0,
            )
            .unwrap();
        for i in 0..(MAX_RUNS + 5) {
            store.record_run(id, "manual", true, "ok", i).unwrap();
        }
        assert_eq!(store.runs().unwrap().len() as i64, MAX_RUNS);
    }
}
