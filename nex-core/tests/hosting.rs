use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use nex_core::{
    proxy::{self, ProxyError},
    sites::{SiteError, SiteStore},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

fn temp_db(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("nex-hosting-{tag}-{nanos}.db"))
}

#[test]
fn site_can_have_many_domains() {
    let s = SiteStore::in_memory().unwrap();
    s.create("blog").unwrap();
    s.create("shop").unwrap();

    s.add_domain("blog", "blog.lan").unwrap();
    s.add_domain("blog", "Www.Blog.lan").unwrap();
    s.add_domain("blog", "blog.lan").unwrap(); // sudah milik situs ini: tidak error

    assert_eq!(s.domains("blog").unwrap(), vec!["blog.lan", "www.blog.lan"]);
    assert_eq!(s.site_for_host("www.blog.lan").unwrap(), Some("blog".to_string()));
    assert_eq!(s.add_domain("shop", "blog.lan"), Err(SiteError::Exists));
    assert_eq!(s.add_domain("ghost", "x.lan"), Err(SiteError::NotFound));
    assert_eq!(s.add_domain("blog", "localhost"), Err(SiteError::InvalidName));
    assert_eq!(s.add_domain("blog", "192.168.1.5"), Err(SiteError::InvalidName));

    s.remove_domain("blog", "blog.lan").unwrap();
    assert_eq!(s.site_for_host("blog.lan").unwrap(), None);
    assert_eq!(s.remove_domain("blog", "blog.lan"), Err(SiteError::NotFound));

    s.delete("blog").unwrap();
    assert!(s.domains("blog").unwrap().is_empty());
    assert_eq!(s.site_for_host("www.blog.lan").unwrap(), None);
}

#[test]
fn legacy_set_host_replaces_all_domains() {
    let s = SiteStore::in_memory().unwrap();
    s.create("blog").unwrap();
    s.add_domain("blog", "a.lan").unwrap();
    s.add_domain("blog", "b.lan").unwrap();

    s.set_host("blog", "c.lan").unwrap();
    assert_eq!(s.domains("blog").unwrap(), vec!["c.lan"]);

    s.set_host("blog", "").unwrap();
    assert!(s.domains("blog").unwrap().is_empty());
}

#[test]
fn legacy_single_host_table_is_migrated_once() {
    let path = temp_db("migrate");
    {
        // Database lama: hanya tabel site_host, tanpa site_domain.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE site_host (hostname TEXT PRIMARY KEY, site TEXT NOT NULL UNIQUE);
             INSERT INTO site_host (hostname, site) VALUES ('old.lan', 'blog');",
        )
        .unwrap();
    }

    {
        let s = SiteStore::open(&path).unwrap();
        s.create("blog").unwrap();
        assert_eq!(s.site_for_host("old.lan").unwrap(), Some("blog".to_string()));
        s.remove_domain("blog", "old.lan").unwrap();
    }

    // Dibuka ulang: hostname yang sudah dilepas tidak boleh kembali dari site_host.
    {
        let s = SiteStore::open(&path).unwrap();
        assert_eq!(s.site_for_host("old.lan").unwrap(), None);
    }

    let _ = std::fs::remove_file(&path);
}

/// Server TCP palsu: membaca request sampai body `hello` terkirim, lalu membalas dengan
/// status 201, header sendiri, `Transfer-Encoding` yang harus dibuang, dan body hasil cek.
async fn spawn_upstream() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut req = Vec::new();
        let mut chunk = [0u8; 1024];
        while !req.windows(5).any(|w| w == b"hello") {
            let n = stream.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            req.extend_from_slice(&chunk[..n]);
        }
        let text = String::from_utf8_lossy(&req).to_string();
        let body = if text.starts_with("POST /app/x?y=1 HTTP/1.0")
            && text.contains("Host: app.lan")
            && text.contains("X-Forwarded-For: 10.0.0.2")
            && text.contains("Connection: close")
            && !text.contains("Keep-Alive")
        {
            "got POST /app/x?y=1".to_string()
        } else {
            format!("bad request: {text}")
        };
        let response = format!(
            "HTTP/1.1 201 Created\r\nX-Up: yes\r\nTransfer-Encoding: chunked\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
        let _ = stream.shutdown().await;
    });
    port
}

#[tokio::test]
async fn forward_relays_request_and_response() {
    let port = spawn_upstream().await;
    let headers = vec![
        ("Host".to_string(), "app.lan".to_string()),
        ("Content-Type".to_string(), "text/plain".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ];
    let up = proxy::forward(port, "POST", "/app/x?y=1", &headers, b"hello", "10.0.0.2")
        .await
        .unwrap();

    assert_eq!(up.status, 201);
    assert!(up.headers.iter().any(|(k, v)| k == "X-Up" && v == "yes"));
    assert!(!up
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding")));
    assert_eq!(String::from_utf8(up.body).unwrap(), "got POST /app/x?y=1");
}

#[tokio::test]
async fn forward_refuses_system_ports_and_reports_closed_upstream() {
    assert!(matches!(
        proxy::forward(80, "GET", "/", &[], b"", "").await,
        Err(ProxyError::Invalid(_))
    ));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    assert_eq!(
        proxy::forward(port, "GET", "/", &[], b"", "").await,
        Err(ProxyError::Upstream)
    );
}
