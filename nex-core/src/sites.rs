//! Registry situs statis (Phase 5).
//! Setiap situs adalah folder `sites/<nama>` di penyimpanan NEX VPS.
//! Status aktif dan daftar situs disimpan di SQLite. File situs tetap di penyimpanan
//! dan tidak dihapus saat situs dihapus dari registry.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// Nama situs: huruf, angka, `-`, dan `_`, maksimal 64 karakter.
/// Pembatasan ini juga mencegah path traversal, karena `/` dan `.` tidak diizinkan.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
    pub name: String,
    pub active: bool,
}

/// Konfigurasi hostname publik satu situs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicConfig {
    pub site: String,
    pub public_host: String,
    pub scheme: String,
    pub updated_at: i64,
}

/// Satu catatan deploy situs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeployEvent {
    pub site: String,
    pub source: String,
    pub status: String,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SiteError {
    InvalidName,
    Exists,
    NotFound,
    Internal(String),
}

/// Phase 1 hosting publik: konfigurasi hostname publik dan riwayat deploy.
/// Hanya menyimpan data. Tidak membuka port dan tidak membuat tunnel.
const PUBLIC_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_public (
    site TEXT PRIMARY KEY,
    public_host TEXT NOT NULL UNIQUE,
    scheme TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS site_deploy_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    site TEXT NOT NULL,
    source TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT NOT NULL,
    created_at INTEGER NOT NULL
);";

/// Batas riwayat deploy yang disimpan. Baris paling lama dibuang.
const MAX_DEPLOY_ROWS: i64 = 1000;

/// Batas jumlah baris log akses. Baris paling lama dibuang agar penyimpanan tetap kecil.
const MAX_ACCESS_ROWS: i64 = 5000;

const ACCESS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_access (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     ts INTEGER NOT NULL,
     site TEXT NOT NULL,
     path TEXT NOT NULL,
     status INTEGER NOT NULL,
     ip TEXT NOT NULL
 );";

/// Satu baris log akses situs.
#[derive(Debug, Clone, Serialize)]
pub struct AccessEntry {
    pub ts: i64,
    pub site: String,
    pub path: String,
    pub status: u16,
    pub ip: String,
}

const HOST_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_host (
     hostname TEXT PRIMARY KEY,
     site TEXT NOT NULL UNIQUE
 );";

/// Banyak hostname per situs (Phase 10). Tabel `site_host` lama tidak diubah dan
/// hanya disalin sekali ke sini.
const DOMAIN_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS site_domain (
     hostname TEXT PRIMARY KEY,
     site TEXT NOT NULL
 );
 CREATE INDEX IF NOT EXISTS site_domain_site ON site_domain (site);
 CREATE TABLE IF NOT EXISTS site_meta (
     key TEXT PRIMARY KEY,
     value TEXT NOT NULL
 );";

/// Salinan sekali dari `site_host`. Penanda `domain_migrated` mencegah hostname yang sudah
/// dilepas kembali muncul saat database dibuka ulang.
const DOMAIN_MIGRATION: &str = "INSERT OR IGNORE INTO site_domain (hostname, site)
     SELECT hostname, site FROM site_host;
 INSERT OR REPLACE INTO site_meta (key, value) VALUES ('domain_migrated', '1');";

fn site_exists(conn: &Connection, name: &str) -> Result<bool, SiteError> {
    let found: Option<i64> = conn
        .query_row("SELECT 1 FROM sites WHERE name = ?1", params![name], |r| r.get(0))
        .optional()
        .map_err(internal)?;
    Ok(found.is_some())
}

fn domain_owner(conn: &Connection, host: &str) -> Result<Option<String>, SiteError> {
    conn.query_row(
        "SELECT site FROM site_domain WHERE hostname = ?1",
        params![host],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

/// Hostname huruf kecil, angka, `-`, dan `.`. IP dan `localhost` ditolak agar
/// dashboard tidak bisa tertutup oleh situs.
pub fn valid_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host != "localhost"
        && host.chars().any(|c| c.is_ascii_lowercase())
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

pub struct SiteStore {
    conn: Mutex<Connection>,
}

fn internal(e: rusqlite::Error) -> SiteError {
    SiteError::Internal(e.to_string())
}

impl SiteStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(HOST_SCHEMA)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(DOMAIN_SCHEMA)?;
        let migrated: Option<String> = conn
            .query_row(
                "SELECT value FROM site_meta WHERE key = 'domain_migrated'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if migrated.is_none() {
            conn.execute_batch(DOMAIN_MIGRATION)?;
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sites (
                 name TEXT PRIMARY KEY,
                 active INTEGER NOT NULL DEFAULT 1
             );",
        )?;
        conn.execute_batch(ACCESS_SCHEMA)?;
        conn.execute_batch(PUBLIC_SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Mendaftarkan situs baru dalam keadaan aktif.
    pub fn create(&self, name: &str) -> Result<(), SiteError> {
        if !valid_name(name) {
            return Err(SiteError::InvalidName);
        }
        let changed = self
            .conn()
            .execute(
                "INSERT OR IGNORE INTO sites (name, active) VALUES (?1, 1)",
                params![name],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::Exists)
        } else {
            Ok(())
        }
    }

    pub fn set_active(&self, name: &str, active: bool) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE sites SET active = ?2 WHERE name = ?1",
                params![name, active as i64],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Mengatur hostname utama situs dan menggantikan semua hostname lamanya.
    /// String kosong menghapus semua hostname. Dipakai endpoint lama `/api/sites/host`.
    pub fn set_host(&self, name: &str, host: &str) -> Result<(), SiteError> {
        let host = host.trim().to_ascii_lowercase();
        if !host.is_empty() && !valid_hostname(&host) {
            return Err(SiteError::InvalidName);
        }
        let conn = self.conn();
        if !site_exists(&conn, name)? {
            return Err(SiteError::NotFound);
        }
        if !host.is_empty() {
            let owner = domain_owner(&conn, &host)?;
            if owner.is_some_and(|o| o != name) {
                return Err(SiteError::Exists);
            }
        }
        conn.execute("DELETE FROM site_domain WHERE site = ?1", params![name])
            .map_err(internal)?;
        if !host.is_empty() {
            conn.execute(
                "INSERT INTO site_domain (hostname, site) VALUES (?1, ?2)",
                params![host, name],
            )
            .map_err(internal)?;
        }
        Ok(())
    }

    /// Hostname yang terpasang pada situs, diurutkan. Situs yang tidak ada menghasilkan daftar kosong.
    pub fn domains(&self, name: &str) -> Result<Vec<String>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT hostname FROM site_domain WHERE site = ?1 ORDER BY hostname")
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![name], |r| r.get::<_, String>(0))
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    /// Menambahkan satu hostname ke situs. Hostname yang sudah milik situs ini tidak dianggap error.
    pub fn add_domain(&self, name: &str, host: &str) -> Result<(), SiteError> {
        let host = host.trim().to_ascii_lowercase();
        if !valid_hostname(&host) {
            return Err(SiteError::InvalidName);
        }
        let conn = self.conn();
        if !site_exists(&conn, name)? {
            return Err(SiteError::NotFound);
        }
        match domain_owner(&conn, &host)? {
            Some(owner) if owner != name => Err(SiteError::Exists),
            Some(_) => Ok(()),
            None => {
                conn.execute(
                    "INSERT INTO site_domain (hostname, site) VALUES (?1, ?2)",
                    params![host, name],
                )
                .map_err(internal)?;
                Ok(())
            }
        }
    }

    /// Melepas satu hostname dari situs. Hostname milik situs lain tidak tersentuh.
    pub fn remove_domain(&self, name: &str, host: &str) -> Result<(), SiteError> {
        let host = host.trim().to_ascii_lowercase();
        let changed = self
            .conn()
            .execute(
                "DELETE FROM site_domain WHERE site = ?1 AND hostname = ?2",
                params![name, host],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    /// `true` jika situs terdaftar di registry.
    pub fn exists(&self, name: &str) -> Result<bool, SiteError> {
        site_exists(&self.conn(), name)
    }

    /// Nama situs pemilik hostname, jika ada.
    pub fn site_for_host(&self, host: &str) -> Result<Option<String>, SiteError> {
        domain_owner(&self.conn(), host)
    }

    /// Menghapus situs dari registry saja. Folder dan file situs tetap ada.
    pub fn delete(&self, name: &str) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute("DELETE FROM sites WHERE name = ?1", params![name])
            .map_err(internal)?;
        self.conn()
            .execute("DELETE FROM site_domain WHERE site = ?1", params![name])
            .map_err(internal)?;
        self.conn()
            .execute("DELETE FROM site_public WHERE site = ?1", params![name])
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Mengatur hostname publik satu situs. Hanya menyimpan konfigurasi.
    /// Satu hostname publik hanya boleh dipakai satu situs.
    pub fn set_public(&self, site: &str, public_host: &str, scheme: &str) -> Result<PublicConfig, SiteError> {
        if !valid_name(site) || !valid_hostname(public_host) || (scheme != "https" && scheme != "http") {
            return Err(SiteError::InvalidName);
        }
        let conn = self.conn();
        let exists = conn
            .query_row("SELECT 1 FROM sites WHERE name = ?1", params![site], |_| Ok(()))
            .optional()
            .map_err(internal)?
            .is_some();
        if !exists {
            return Err(SiteError::NotFound);
        }
        let taken: Option<String> = conn
            .query_row(
                "SELECT site FROM site_public WHERE public_host = ?1 AND site <> ?2",
                params![public_host, site],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        if taken.is_some() {
            return Err(SiteError::Exists);
        }
        let ts = now_secs();
        conn.execute(
            "INSERT INTO site_public (site, public_host, scheme, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(site) DO UPDATE SET public_host = excluded.public_host,
                 scheme = excluded.scheme, updated_at = excluded.updated_at",
            params![site, public_host, scheme, ts],
        )
        .map_err(internal)?;
        Ok(PublicConfig {
            site: site.to_string(),
            public_host: public_host.to_string(),
            scheme: scheme.to_string(),
            updated_at: ts,
        })
    }

    /// Menghapus konfigurasi hostname publik. `NotFound` jika situs belum punya konfigurasi.
    pub fn remove_public(&self, site: &str) -> Result<(), SiteError> {
        let changed = self
            .conn()
            .execute("DELETE FROM site_public WHERE site = ?1", params![site])
            .map_err(internal)?;
        if changed == 0 {
            Err(SiteError::NotFound)
        } else {
            Ok(())
        }
    }

    pub fn public_all(&self) -> Result<Vec<PublicConfig>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT site, public_host, scheme, updated_at FROM site_public ORDER BY site")
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PublicConfig {
                    site: r.get(0)?,
                    public_host: r.get(1)?,
                    scheme: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    /// Jumlah kunjungan yang masih tersimpan di log akses. Log dibatasi `MAX_ACCESS_ROWS`,
    /// jadi angka ini adalah hitungan dari log terbaru, bukan total sepanjang waktu.
    pub fn access_count(&self, site: &str) -> Result<i64, SiteError> {
        self.conn()
            .query_row(
                "SELECT COUNT(*) FROM site_access WHERE site = ?1",
                params![site],
                |r| r.get(0),
            )
            .map_err(internal)
    }

    pub fn record_deploy(&self, site: &str, source: &str, status: &str, message: &str) -> Result<(), SiteError> {
        let ts = now_secs();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO site_deploy_events (site, source, status, message, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![site, source, status, message, ts],
        )
        .map_err(internal)?;
        conn.execute(
            "DELETE FROM site_deploy_events WHERE id <= (SELECT MAX(id) FROM site_deploy_events) - ?1",
            params![MAX_DEPLOY_ROWS],
        )
        .map_err(internal)?;
        Ok(())
    }

    /// Riwayat deploy satu situs, terbaru dulu.
    pub fn deploy_events(&self, site: &str, limit: i64) -> Result<Vec<DeployEvent>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT site, source, status, message, created_at FROM site_deploy_events
                 WHERE site = ?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![site, limit], |r| {
                Ok(DeployEvent {
                    site: r.get(0)?,
                    source: r.get(1)?,
                    status: r.get(2)?,
                    message: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    pub fn last_deploy(&self, site: &str) -> Result<Option<DeployEvent>, SiteError> {
        Ok(self.deploy_events(site, 1)?.into_iter().next())
    }

    /// `true` hanya jika situs terdaftar dan aktif.
    pub fn is_active(&self, name: &str) -> Result<bool, SiteError> {
        let active: Option<i64> = self
            .conn()
            .query_row(
                "SELECT active FROM sites WHERE name = ?1",
                params![name],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        Ok(active == Some(1))
    }

    /// Mencatat satu permintaan ke situs. Baris lama dibuang jika melewati batas.
    pub fn record_access(&self, site: &str, path: &str, status: u16, ip: &str) -> Result<(), SiteError> {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let path: String = path.chars().take(256).collect();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO site_access (ts, site, path, status, ip) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ts, site, path, status as i64, ip],
        )
        .map_err(internal)?;
        conn.execute(
            "DELETE FROM site_access WHERE id <= (SELECT MAX(id) FROM site_access) - ?1",
            params![MAX_ACCESS_ROWS],
        )
        .map_err(internal)?;
        Ok(())
    }

    /// Log akses terbaru dulu. `site` kosong berarti semua situs.
    pub fn access_logs(&self, site: Option<&str>, limit: i64) -> Result<Vec<AccessEntry>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT ts, site, path, status, ip FROM site_access
                 WHERE ?1 IS NULL OR site = ?1
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![site, limit], |r| {
                Ok(AccessEntry {
                    ts: r.get(0)?,
                    site: r.get(1)?,
                    path: r.get(2)?,
                    status: r.get::<_, i64>(3)? as u16,
                    ip: r.get(4)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    pub fn list(&self) -> Result<Vec<Site>, SiteError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT name, active FROM sites ORDER BY name")
            .map_err(internal)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Site {
                    name: r.get(0)?,
                    active: r.get::<_, i64>(1)? == 1,
                })
            })
            .map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }
}

/// Tipe konten berdasarkan akhiran file. Yang tidak dikenal dikirim sebagai biner.
pub fn mime_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
