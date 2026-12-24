//! Reverse proxy sederhana (Phase 10).
//!
//! Aturan rute: `hostname` + `path_prefix` diteruskan ke `127.0.0.1:<port>`. Tujuan selalu
//! loopback, jadi server tidak bisa dipakai untuk menjangkau alamat lain. Port server sendiri
//! ditolak di lapisan HTTP supaya tidak terjadi loop.
//!
//! Batasan: permintaan dan respons di-buffer penuh (tanpa streaming), WebSocket tidak
//! diteruskan, dan upstream dibaca sebagai HTTP/1.0 (`Connection: close`).

use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

/// Batas jumlah rute proxy.
pub const MAX_ROUTES: i64 = 50;
/// Batas body permintaan yang diteruskan.
pub const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
/// Batas respons upstream yang di-buffer.
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(60);

/// Port terendah yang boleh dijadikan tujuan. Port sistem tidak diizinkan.
pub const MIN_PORT: u16 = 1024;

/// Prefix yang dipakai router internal dan tidak boleh diambil proxy.
const RESERVED_PREFIXES: [&str; 3] = ["/api", "/sites", "/s"];

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS proxy_routes (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     hostname TEXT NOT NULL,
     path_prefix TEXT NOT NULL,
     port INTEGER NOT NULL,
     enabled INTEGER NOT NULL DEFAULT 1,
     UNIQUE (hostname, path_prefix)
 );";

/// Hop-by-hop header tidak boleh diteruskan ke atau dari upstream.
const HOP_BY_HOP: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "proxy-authorization",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProxyRoute {
    pub id: i64,
    pub hostname: String,
    pub path_prefix: String,
    pub port: u16,
    pub enabled: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProxyError {
    Invalid(&'static str),
    Exists,
    NotFound,
    Full,
    /// Upstream tidak bisa dihubungi, timeout, atau mengirim respons yang tidak valid.
    Upstream,
    BadResponse,
    TooLarge,
    Internal(String),
}

/// Hasil dari upstream, siap dikirim ulang ke klien.
#[derive(Debug, PartialEq, Eq)]
pub struct Upstream {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Prefix path: diawali `/`, tanpa `..`, `//`, query, atau spasi. Prefix reserved ditolak.
/// Prefix `/` berarti semua path.
pub fn valid_prefix(prefix: &str) -> bool {
    prefix.starts_with('/')
        && prefix.len() <= 128
        && !prefix.contains("//")
        && !prefix.contains("..")
        && !prefix.contains('\\')
        && !prefix
            .chars()
            .any(|c| c.is_control() || c == ' ' || c == '?' || c == '#')
        && !RESERVED_PREFIXES
            .iter()
            .any(|r| prefix == *r || prefix.starts_with(&format!("{r}/")))
}

/// Membuang `/` di akhir prefix (kecuali prefix `/` sendiri).
pub fn normalize_prefix(prefix: &str) -> String {
    if prefix.len() > 1 {
        prefix.trim_end_matches('/').to_string()
    } else {
        prefix.to_string()
    }
}

/// Apakah path termasuk prefix. `/app` cocok dengan `/app` dan `/app/...`, tidak dengan `/apple`.
pub fn prefix_matches(prefix: &str, path: &str) -> bool {
    if prefix == "/" {
        return true;
    }
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

/// Mengubah respons mentah HTTP/1.x menjadi status, header, dan body.
pub fn parse_response(raw: &[u8]) -> Result<Upstream, ProxyError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(ProxyError::BadResponse)?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or(ProxyError::BadResponse)?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|s| (100..=599).contains(s))
        .ok_or(ProxyError::BadResponse)?;

    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let name = k.trim();
            let lower = name.to_ascii_lowercase();
            // Content-Length dihitung ulang oleh server NEX dari body yang sebenarnya.
            if HOP_BY_HOP.contains(&lower.as_str()) || lower == "content-length" || name.is_empty() {
                continue;
            }
            headers.push((name.to_string(), v.trim().to_string()));
        }
    }
    Ok(Upstream {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    })
}

/// Meneruskan satu permintaan ke `127.0.0.1:port` dan membaca respons penuhnya.
pub async fn forward(
    port: u16,
    method: &str,
    path_and_query: &str,
    headers: &[(String, String)],
    body: &[u8],
    peer: &str,
) -> Result<Upstream, ProxyError> {
    if port < MIN_PORT {
        return Err(ProxyError::Invalid("port tujuan tidak diizinkan"));
    }
    let mut head = format!("{method} {path_and_query} HTTP/1.0\r\n");
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if HOP_BY_HOP.contains(&lower.as_str()) || lower == "content-length" || lower == "x-forwarded-for" {
            continue;
        }
        // Header yang mengandung CR/LF bisa dipakai untuk menyisipkan header lain.
        if name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            continue;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !peer.is_empty() {
        head.push_str(&format!("X-Forwarded-For: {peer}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));

    let exchange = async {
        let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(("127.0.0.1", port)))
            .await
            .map_err(|_| ProxyError::Upstream)?
            .map_err(|_| ProxyError::Upstream)?;
        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|_| ProxyError::Upstream)?;
        stream.write_all(body).await.map_err(|_| ProxyError::Upstream)?;
        let mut raw = Vec::new();
        (&mut stream)
            .take(MAX_RESPONSE_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .await
            .map_err(|_| ProxyError::Upstream)?;
        Ok::<Vec<u8>, ProxyError>(raw)
    };
    let raw = timeout(IO_TIMEOUT, exchange)
        .await
        .map_err(|_| ProxyError::Upstream)??;
    if raw.len() > MAX_RESPONSE_BYTES {
        return Err(ProxyError::TooLarge);
    }
    parse_response(&raw)
}

pub struct ProxyStore {
    conn: Mutex<Connection>,
}

fn internal(e: rusqlite::Error) -> ProxyError {
    ProxyError::Internal(e.to_string())
}

impl ProxyStore {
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

    /// Membuat rute baru. Validasi port terhadap port server dilakukan pemanggil.
    pub fn create(&self, hostname: &str, path_prefix: &str, port: u16) -> Result<ProxyRoute, ProxyError> {
        let hostname = hostname.trim().to_ascii_lowercase();
        if !crate::sites::valid_hostname(&hostname) {
            return Err(ProxyError::Invalid("hostname tidak valid"));
        }
        if !valid_prefix(path_prefix) {
            return Err(ProxyError::Invalid(
                "path tidak valid (diawali /, tanpa .. dan //, dan tidak memakai /api, /sites, /s)",
            ));
        }
        if port < MIN_PORT {
            return Err(ProxyError::Invalid("port harus 1024 atau lebih"));
        }
        let prefix = normalize_prefix(path_prefix);
        let conn = self.conn();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM proxy_routes", [], |r| r.get(0))
            .map_err(internal)?;
        if count >= MAX_ROUTES {
            return Err(ProxyError::Full);
        }
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM proxy_routes WHERE hostname = ?1 AND path_prefix = ?2",
                params![hostname, prefix],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        if exists.is_some() {
            return Err(ProxyError::Exists);
        }
        conn.execute(
            "INSERT INTO proxy_routes (hostname, path_prefix, port, enabled) VALUES (?1, ?2, ?3, 1)",
            params![hostname, prefix, port as i64],
        )
        .map_err(internal)?;
        Ok(ProxyRoute {
            id: conn.last_insert_rowid(),
            hostname,
            path_prefix: prefix,
            port,
            enabled: true,
        })
    }

    pub fn list(&self) -> Result<Vec<ProxyRoute>, ProxyError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT id, hostname, path_prefix, port, enabled FROM proxy_routes ORDER BY id")
            .map_err(internal)?;
        let rows = stmt.query_map([], row_to_route).map_err(internal)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(internal)
    }

    pub fn set_enabled(&self, id: i64, enabled: bool) -> Result<(), ProxyError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE proxy_routes SET enabled = ?2 WHERE id = ?1",
                params![id, enabled as i64],
            )
            .map_err(internal)?;
        if changed == 0 {
            Err(ProxyError::NotFound)
        } else {
            Ok(())
        }
    }

    pub fn delete(&self, id: i64) -> Result<(), ProxyError> {
        let changed = self
            .conn()
            .execute("DELETE FROM proxy_routes WHERE id = ?1", params![id])
            .map_err(internal)?;
        if changed == 0 {
            Err(ProxyError::NotFound)
        } else {
            Ok(())
        }
    }

    /// Rute aktif yang cocok dengan host dan path. Prefix terpanjang menang.
    pub fn match_route(&self, host: &str, path: &str) -> Result<Option<ProxyRoute>, ProxyError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, hostname, path_prefix, port, enabled FROM proxy_routes
                 WHERE hostname = ?1 AND enabled = 1",
            )
            .map_err(internal)?;
        let rows = stmt
            .query_map(params![host], row_to_route)
            .map_err(internal)?;
        let mut best: Option<ProxyRoute> = None;
        for route in rows {
            let route = route.map_err(internal)?;
            if !prefix_matches(&route.path_prefix, path) {
                continue;
            }
            let longer = best
                .as_ref()
                .map_or(true, |b| route.path_prefix.len() > b.path_prefix.len());
            if longer {
                best = Some(route);
            }
        }
        Ok(best)
    }
}

fn row_to_route(r: &rusqlite::Row<'_>) -> rusqlite::Result<ProxyRoute> {
    Ok(ProxyRoute {
        id: r.get(0)?,
        hostname: r.get(1)?,
        path_prefix: r.get(2)?,
        port: r.get::<_, i64>(3)? as u16,
        enabled: r.get::<_, i64>(4)? == 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_rules() {
        assert!(valid_prefix("/"));
        assert!(valid_prefix("/app"));
        assert!(valid_prefix("/app/v2/"));
        assert!(!valid_prefix("app"));
        assert!(!valid_prefix("/a/../b"));
        assert!(!valid_prefix("/a//b"));
        assert!(!valid_prefix("/a?x=1"));
        assert!(!valid_prefix("/api"));
        assert!(!valid_prefix("/api/x"));
        assert!(!valid_prefix("/sites"));
        assert!(!valid_prefix("/s/abc"));
        assert!(valid_prefix("/apple"));
    }

    #[test]
    fn prefix_matching_respects_segments() {
        assert!(prefix_matches("/", "/anything"));
        assert!(prefix_matches("/app", "/app"));
        assert!(prefix_matches("/app", "/app/x"));
        assert!(!prefix_matches("/app", "/apple"));
    }

    #[test]
    fn parse_response_strips_hop_headers() {
        let raw = b"HTTP/1.1 201 Created\r\nX-Test: 1\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\nok";
        let up = parse_response(raw).unwrap();
        assert_eq!(up.status, 201);
        assert_eq!(up.headers, vec![("X-Test".to_string(), "1".to_string())]);
        assert_eq!(up.body, b"ok");
        assert_eq!(parse_response(b"tanpa header"), Err(ProxyError::BadResponse));
        assert_eq!(parse_response(b"HTTP/1.1 999 X\r\n\r\n"), Err(ProxyError::BadResponse));
    }

    #[test]
    fn create_validates_and_longest_prefix_wins() {
        let s = ProxyStore::in_memory().unwrap();
        assert!(matches!(s.create("localhost", "/", 8081), Err(ProxyError::Invalid(_))));
        assert!(matches!(s.create("app.lan", "/x", 80), Err(ProxyError::Invalid(_))));
        let root = s.create("app.lan", "/", 8081).unwrap();
        let deep = s.create("app.lan", "/v2/", 8082).unwrap();
        assert_eq!(deep.path_prefix, "/v2");
        assert_eq!(s.create("app.lan", "/v2", 8083), Err(ProxyError::Exists));

        assert_eq!(s.match_route("app.lan", "/v2/item").unwrap().unwrap().id, deep.id);
        assert_eq!(s.match_route("app.lan", "/other").unwrap().unwrap().id, root.id);
        assert!(s.match_route("other.lan", "/").unwrap().is_none());

        s.set_enabled(deep.id, false).unwrap();
        assert_eq!(s.match_route("app.lan", "/v2/item").unwrap().unwrap().id, root.id);
        s.delete(root.id).unwrap();
        assert_eq!(s.delete(root.id), Err(ProxyError::NotFound));
        assert_eq!(s.list().unwrap().len(), 1);
    }
}
