use std::{net::SocketAddr, time::Duration};

use nex_core::{
    engine::ServerEngine,
    services::{ServiceError, ServiceId, ServiceStore},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

/// Request HTTP sederhana, sama dengan tes HTTP lainnya. Mengembalikan (status, body).
async fn request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = body.unwrap_or("");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !body.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
    }
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).await.unwrap();

    let mut buf = Vec::new();
    timeout(Duration::from_secs(5), s.read_to_end(&mut buf))
        .await
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let payload = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, payload)
}

#[test]
fn keys_roundtrip_and_only_four_are_toggleable() {
    for id in ServiceId::ALL {
        assert_eq!(ServiceId::from_key(id.key()), Some(id));
    }
    assert_eq!(ServiceId::from_key("tidak-ada"), None);

    let toggles: Vec<ServiceId> = ServiceId::ALL
        .into_iter()
        .filter(|s| s.toggleable())
        .collect();
    assert_eq!(
        toggles,
        vec![
            ServiceId::ApiServer,
            ServiceId::FileServer,
            ServiceId::WebsiteHosting,
            ServiceId::MediaServer
        ]
    );
}

#[test]
fn toggle_defaults_to_enabled_and_changes_only_one_service() {
    let s = ServiceStore::in_memory().unwrap();
    assert!(s.is_enabled(ServiceId::FileServer));

    s.set_enabled(ServiceId::FileServer, false).unwrap();
    assert!(!s.is_enabled(ServiceId::FileServer));
    assert!(s.is_enabled(ServiceId::ApiServer));

    s.set_enabled(ServiceId::FileServer, true).unwrap();
    assert!(s.is_enabled(ServiceId::FileServer));
}

#[test]
fn web_server_and_database_cannot_be_disabled() {
    let s = ServiceStore::in_memory().unwrap();
    assert_eq!(
        s.set_enabled(ServiceId::WebServer, false),
        Err(ServiceError::NotToggleable)
    );
    assert_eq!(
        s.set_enabled(ServiceId::Database, false),
        Err(ServiceError::NotToggleable)
    );
    assert!(s.is_enabled(ServiceId::WebServer));
    assert!(s.is_enabled(ServiceId::Database));
}

#[test]
fn disabled_state_survives_reopen() {
    let path = std::env::temp_dir().join(format!("nex-services-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let s = ServiceStore::open(&path).unwrap();
        s.set_enabled(ServiceId::WebsiteHosting, false).unwrap();
    }
    let s = ServiceStore::open(&path).unwrap();
    assert!(!s.is_enabled(ServiceId::WebsiteHosting));
    drop(s);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn disabling_file_server_blocks_files_over_http() {
    let engine = ServerEngine::new(addr(18150));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, _) = request(18150, "GET", "/api/files?path=", Some(&token), None).await;
    assert_eq!(code, 200);

    let (code, body) = request(
        18150,
        "POST",
        "/api/services/toggle",
        Some(&token),
        Some(r#"{"id":"file_server","enabled":false}"#),
    )
    .await;
    assert_eq!(code, 200, "{body}");

    // File Server mati: akses file ditolak dengan 503, bukan 200.
    let (code, body) = request(18150, "GET", "/api/files?path=", Some(&token), None).await;
    assert_eq!(code, 503, "{body}");
    assert!(body.contains("nonaktif"), "{body}");

    // Layanan lain tidak ikut mati, dan daftar layanan tetap bisa dibaca.
    let (code, _) = request(18150, "GET", "/api/status", Some(&token), None).await;
    assert_eq!(code, 200);
    let (code, body) = request(18150, "GET", "/api/services", Some(&token), None).await;
    assert_eq!(code, 200);
    assert!(body.contains("file_server") && body.contains("File Server"), "{body}");

    // Dinyalakan lagi: akses file kembali normal.
    let (code, _) = request(
        18150,
        "POST",
        "/api/services/toggle",
        Some(&token),
        Some(r#"{"id":"file_server","enabled":true}"#),
    )
    .await;
    assert_eq!(code, 200);
    let (code, _) = request(18150, "GET", "/api/files?path=", Some(&token), None).await;
    assert_eq!(code, 200);

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn web_server_cannot_be_toggled_over_http() {
    let engine = ServerEngine::new(addr(18151));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, _) = request(
        18151,
        "POST",
        "/api/services/toggle",
        Some(&token),
        Some(r#"{"id":"web_server","enabled":false}"#),
    )
    .await;
    assert_eq!(code, 400);

    engine.stop().await.unwrap();
}
