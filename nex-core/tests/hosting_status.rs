//! Tes HTTP Phase 1 hosting publik: status, health, konfigurasi hostname, dan penolakan duplikat.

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

/// Mengirim satu request HTTP. Mengembalikan (status, body).
async fn send(port: u16, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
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
    let code: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body_out = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (code, body_out)
}

#[tokio::test]
async fn hosting_status_health_and_public_config_over_http() {
    let engine = ServerEngine::new(addr(18166));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.sites().create("kopi").unwrap();
    engine.sites().add_domain("kopi", "kopi.example.com").unwrap();
    engine.sites().create("portfolio").unwrap();
    engine.start().await.unwrap();

    // Endpoint status dan health menolak tanpa token.
    let (code, _) = send(18166, "GET", "/api/hosting/status", None, "").await;
    assert_eq!(code, 401);

    // Status berisi data nyata: situs, domain, dan kesiapan.
    let (code, body) = send(18166, "GET", "/api/hosting/status", Some(&token), "").await;
    assert_eq!(code, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["listener"]["reachable"], true);
    let sites = v["sites"].as_array().unwrap();
    let kopi = sites.iter().find(|s| s["name"] == "kopi").unwrap();
    assert_eq!(kopi["ready"], true);
    let portfolio = sites.iter().find(|s| s["name"] == "portfolio").unwrap();
    assert_eq!(portfolio["ready"], false, "situs tanpa domain belum siap");

    // Health: dua situs, satu tanpa domain.
    let (code, body) = send(18166, "GET", "/api/hosting/health", Some(&token), "").await;
    assert_eq!(code, 200, "{body}");
    let h: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(h["status"], "ok");
    assert_eq!(h["sites_total"], 2);
    assert_eq!(h["sites_without_domain"], 1);

    // Simpan hostname publik untuk kopi.
    let (code, body) = send(
        18166,
        "POST",
        "/api/hosting/public",
        Some(&token),
        r#"{"name":"kopi","public_host":"kopi.nayze.cc"}"#,
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("kopi.nayze.cc"));

    // Hostname yang sama untuk situs lain ditolak dengan 409.
    let (code, _) = send(
        18166,
        "POST",
        "/api/hosting/public",
        Some(&token),
        r#"{"name":"portfolio","public_host":"kopi.nayze.cc"}"#,
    )
    .await;
    assert_eq!(code, 409);

    // IP dan localhost ditolak sebelum menyentuh penyimpanan.
    let (code, _) = send(
        18166,
        "POST",
        "/api/hosting/public",
        Some(&token),
        r#"{"name":"kopi","public_host":"localhost"}"#,
    )
    .await;
    assert_eq!(code, 400);

    // Hapus konfigurasi publik.
    let (code, _) = send(
        18166,
        "POST",
        "/api/hosting/public/remove",
        Some(&token),
        r#"{"name":"kopi"}"#,
    )
    .await;
    assert_eq!(code, 200);

    engine.stop().await.unwrap();
}
