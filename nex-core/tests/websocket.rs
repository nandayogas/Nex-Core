use std::{net::SocketAddr, time::Duration};

use nex_core::engine::{ServerEngine, ServerState};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

/// Engine dengan admin sudah dibuat dan sesi login aktif. Mengembalikan token.
fn engine_with_admin(port: u16) -> (ServerEngine, String) {
    let engine = ServerEngine::new(addr(port));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    (engine, token)
}

/// Kirim request upgrade WebSocket secara manual, tanpa library tambahan.
async fn open_ws(port: u16, token: Option<&str>) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let path = match token {
        Some(t) => format!("/api/ws?token={t}"),
        None => "/api/ws".to_string(),
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    s
}

async fn read_status_line(s: &mut TcpStream) -> String {
    let mut buf = vec![0u8; 512];
    let n = timeout(Duration::from_secs(5), s.read(&mut buf))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&buf[..n]).to_string()
}

#[tokio::test]
async fn websocket_upgrade_with_token_returns_101() {
    let (engine, token) = engine_with_admin(18110);
    engine.start().await.unwrap();

    let mut s = open_ws(18110, Some(&token)).await;
    let head = read_status_line(&mut s).await;
    assert!(head.starts_with("HTTP/1.1 101"), "respons: {head}");

    drop(s);
    engine.stop().await.unwrap();
}

#[tokio::test]
async fn websocket_without_token_is_rejected() {
    let (engine, _token) = engine_with_admin(18112);
    engine.start().await.unwrap();

    let mut s = open_ws(18112, None).await;
    let head = read_status_line(&mut s).await;
    assert!(head.starts_with("HTTP/1.1 401"), "respons: {head}");

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn stop_is_not_blocked_by_open_websocket() {
    let (engine, token) = engine_with_admin(18111);
    engine.start().await.unwrap();

    let mut s = open_ws(18111, Some(&token)).await;
    let head = read_status_line(&mut s).await;
    assert!(head.starts_with("HTTP/1.1 101"), "koneksi harus terbuka dulu: {head}");

    timeout(Duration::from_secs(5), engine.stop())
        .await
        .expect("stop macet karena WebSocket masih terbuka")
        .unwrap();
    assert_eq!(engine.state().await, ServerState::Stopped);
}
