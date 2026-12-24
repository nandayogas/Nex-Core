//! Manajemen layanan (Phase 4).
//! Lima layanan: Web Server, Database, API Server, File Server, dan Website Hosting.
//! Hanya tiga yang bisa dimatikan: API Server, File Server, dan Website Hosting.
//! Web Server dan Database selalu aktif selama engine berjalan.
//! Status aktif disimpan di SQLite, jadi tetap sama setelah server dimulai ulang.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceId {
    WebServer,
    Database,
    ApiServer,
    FileServer,
    WebsiteHosting,
    MediaServer,
}

impl ServiceId {
    pub const ALL: [ServiceId; 6] = [
        ServiceId::WebServer,
        ServiceId::Database,
        ServiceId::ApiServer,
        ServiceId::FileServer,
        ServiceId::WebsiteHosting,
        ServiceId::MediaServer,
    ];

    /// Kunci stabil untuk API dan database.
    pub fn key(self) -> &'static str {
        match self {
            ServiceId::WebServer => "web_server",
            ServiceId::Database => "database",
            ServiceId::ApiServer => "api_server",
            ServiceId::FileServer => "file_server",
            ServiceId::WebsiteHosting => "website_hosting",
            ServiceId::MediaServer => "media_server",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Nama yang ditampilkan di aplikasi.
    pub fn label(self) -> &'static str {
        match self {
            ServiceId::WebServer => "Web Server",
            ServiceId::Database => "Database",
            ServiceId::ApiServer => "API Server",
            ServiceId::FileServer => "File Server",
            ServiceId::WebsiteHosting => "Website Hosting",
            ServiceId::MediaServer => "Media Server",
        }
    }

    /// Layanan yang boleh dimatikan dari aplikasi.
    pub fn toggleable(self) -> bool {
        matches!(
            self,
            ServiceId::ApiServer
                | ServiceId::FileServer
                | ServiceId::WebsiteHosting
                | ServiceId::MediaServer
        )
    }

    /// Keterangan singkat untuk layar. Port memakai alamat bind engine yang sebenarnya.
    pub fn detail(self, port: u16) -> String {
        match self {
            ServiceId::WebServer => format!("Port {port}"),
            ServiceId::Database => "SQLite lokal".to_string(),
            ServiceId::ApiServer => format!("Port {port} - /api"),
            ServiceId::FileServer => format!("Port {port} - /api/files"),
            ServiceId::WebsiteHosting => format!("Port {port} - /sites"),
            ServiceId::MediaServer => format!("Port {port} - /api/media"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ServiceError {
    NotToggleable,
    Internal(String),
}

fn internal(e: rusqlite::Error) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

pub struct ServiceStore {
    conn: Mutex<Connection>,
}

impl ServiceStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS services (
                 id TEXT PRIMARY KEY,
                 enabled INTEGER NOT NULL DEFAULT 1
             );
             CREATE TABLE IF NOT EXISTS service_installs (
                 id TEXT PRIMARY KEY,
                 installed INTEGER NOT NULL DEFAULT 1
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Layanan yang tidak bisa dimatikan selalu aktif. Layanan lain default aktif.
    /// Jika database gagal dibaca, layanan tetap dianggap aktif, bukan dimatikan diam-diam.
    pub fn is_enabled(&self, id: ServiceId) -> bool {
        if !id.toggleable() {
            return true;
        }
        if !self.is_installed(id) {
            return false;
        }
        let row: rusqlite::Result<Option<i64>> = self
            .conn()
            .query_row(
                "SELECT enabled FROM services WHERE id = ?1",
                params![id.key()],
                |r| r.get(0),
            )
            .optional();
        !matches!(row, Ok(Some(0)))
    }

    /// Aplikasi terpasang. Aplikasi inti selalu terpasang. Default aplikasi lain juga terpasang.
    /// Jika database gagal dibaca, dianggap terpasang, sama seperti `is_enabled`.
    pub fn is_installed(&self, id: ServiceId) -> bool {
        if !id.toggleable() {
            return true;
        }
        let row: rusqlite::Result<Option<i64>> = self
            .conn()
            .query_row(
                "SELECT installed FROM service_installs WHERE id = ?1",
                params![id.key()],
                |r| r.get(0),
            )
            .optional();
        !matches!(row, Ok(Some(0)))
    }

    /// Memasang atau melepas aplikasi. Data di penyimpanan tidak disentuh.
    pub fn set_installed(&self, id: ServiceId, installed: bool) -> Result<(), ServiceError> {
        if !id.toggleable() {
            return Err(ServiceError::NotToggleable);
        }
        self.conn()
            .execute(
                "INSERT INTO service_installs (id, installed) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET installed = excluded.installed",
                params![id.key(), installed as i64],
            )
            .map_err(internal)?;
        Ok(())
    }

    pub fn set_enabled(&self, id: ServiceId, enabled: bool) -> Result<(), ServiceError> {
        if !id.toggleable() {
            return Err(ServiceError::NotToggleable);
        }
        self.conn()
            .execute(
                "INSERT INTO services (id, enabled) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET enabled = excluded.enabled",
                params![id.key(), enabled as i64],
            )
            .map_err(internal)?;
        Ok(())
    }

    /// Semua layanan beserta status aktifnya, sesuai urutan `ServiceId::ALL`.
    pub fn list(&self) -> Vec<(ServiceId, bool)> {
        ServiceId::ALL
            .into_iter()
            .map(|id| (id, self.is_enabled(id)))
            .collect()
    }
}
