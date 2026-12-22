use std::{net::SocketAddr, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

/// Request HTTP sederhana, tanpa library tambahan. Mengembalikan (status, body).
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

/// Tunggu sampai /api/status memuat teks `want`, misalnya "STOPPED".
async fn wait_for_state(port: u16, token: &str, want: &str) {
    for _ in 0..50 {
        let (_, body) = request(port, "GET", "/api/status", Some(token), None).await;
        if body.contains(want) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("state tidak berubah ke {want}");
}

#[tokio::test]
async fn protected_endpoints_require_login() {
    let engine = ServerEngine::new(addr(18120));
    engine.start().await.unwrap();

    // Tanpa token: ditolak.
    let (code, _) = request(18120, "GET", "/api/status", None, None).await;
    assert_eq!(code, 401);

    // Health tetap publik.
    let (code, _) = request(18120, "GET", "/api/health", None, None).await;
    assert_eq!(code, 200);

    // Setup admin pertama.
    let (code, body) = request(
        18120,
        "POST",
        "/api/auth/setup",
        None,
        Some(r#"{"password":"rahasia123"}"#),
    )
    .await;
    assert_eq!(code, 201, "{body}");

    // Login mendapat token.
    let (code, body) = request(
        18120,
        "POST",
        "/api/auth/login",
        None,
        Some(r#"{"password":"rahasia123"}"#),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let token = v["token"].as_str().unwrap().to_string();

    // Dengan token: status bisa dibaca.
    let (code, body) = request(18120, "GET", "/api/status", Some(&token), None).await;
    assert_eq!(code, 200);
    assert!(body.contains("RUNNING"), "{body}");

    // Logout mencabut sesi.
    let (code, _) = request(18120, "POST", "/api/auth/logout", Some(&token), None).await;
    assert_eq!(code, 200);
    let (code, _) = request(18120, "GET", "/api/status", Some(&token), None).await;
    assert_eq!(code, 401);

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn wrong_password_is_rejected_over_http() {
    let engine = ServerEngine::new(addr(18121));
    engine.start().await.unwrap();

    request(
        18121,
        "POST",
        "/api/auth/setup",
        None,
        Some(r#"{"password":"rahasia123"}"#),
    )
    .await;
    let (code, _) = request(
        18121,
        "POST",
        "/api/auth/login",
        None,
        Some(r#"{"password":"salah-banget"}"#),
    )
    .await;
    assert_eq!(code, 401);

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn dashboard_is_public_and_server_control_needs_login() {
    let engine = ServerEngine::new(addr(18122));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    // Halaman dashboard bisa dibuka tanpa login.
    let (code, body) = request(18122, "GET", "/", None, None).await;
    assert_eq!(code, 200);
    assert!(body.contains("NEX VPS"), "{body}");

    // Kontrol server butuh token.
    let (code, _) = request(18122, "POST", "/api/server/stop", None, None).await;
    assert_eq!(code, 401);

    // Stop lewat API: respons langsung, lalu state berubah ke STOPPED.
    let (code, body) = request(18122, "POST", "/api/server/stop", Some(&token), None).await;
    assert_eq!(code, 200, "{body}");
    wait_for_state(18122, &token, "STOPPED").await;

    // Start lewat API, lalu status RUNNING.
    let (code, body) = request(18122, "POST", "/api/server/start", Some(&token), None).await;
    assert_eq!(code, 200, "{body}");
    wait_for_state(18122, &token, "RUNNING").await;

    // Stop lagi lewat API.
    let (code, body) = request(18122, "POST", "/api/server/stop", Some(&token), None).await;
    assert_eq!(code, 200, "{body}");
    wait_for_state(18122, &token, "STOPPED").await;
}
