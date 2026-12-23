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

/// Request HTTP sederhana. Mengembalikan status saja.
async fn post_status(port: u16, path: &str, body: &str) -> u16 {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    timeout(Duration::from_secs(5), s.read_to_end(&mut buf))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&buf)
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn login_endpoint_is_rate_limited_per_ip() {
    let engine = ServerEngine::new(addr(18164));
    engine.auth().setup("rahasia123").unwrap();
    engine.start().await.unwrap();

    // Permintaan ke-61 dari IP yang sama harus ditolak oleh pembatas laju.
    let mut codes = Vec::new();
    for _ in 0..61 {
        codes.push(post_status(18164, "/api/auth/login", r#"{"password":"salah"}"#).await);
    }
    assert_eq!(codes[60], 429, "{codes:?}");

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn unguarded_endpoint_is_not_rate_limited() {
    let engine = ServerEngine::new(addr(18165));
    engine.auth().setup("rahasia123").unwrap();
    engine.start().await.unwrap();

    for _ in 0..61 {
        post_status(18165, "/api/auth/login", r#"{"password":"salah"}"#).await;
    }
    // /api/health tidak dijaga, jadi tetap 200 walau login sudah dibatasi.
    let mut s = TcpStream::connect(("127.0.0.1", 18165)).await.unwrap();
    s.write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf);
    assert_eq!(text.split_whitespace().nth(1), Some("200"));

    engine.stop().await.unwrap();
}
