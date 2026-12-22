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

/// Kirim request upgrade WebSocket secara manual, tanpa library tambahan.
async fn open_ws(port: u16) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!(
        "GET /api/ws HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    s
}

#[tokio::test]
async fn websocket_upgrade_returns_101() {
    let engine = ServerEngine::new(addr(18110));
    engine.start().await.unwrap();

    let mut s = open_ws(18110).await;
    let mut buf = vec![0u8; 512];
    let n = timeout(Duration::from_secs(5), s.read(&mut buf))
        .await
        .unwrap()
        .unwrap();
    let head = String::from_utf8_lossy(&buf[..n]);
    assert!(head.starts_with("HTTP/1.1 101"), "respons: {head}");

    drop(s);
    engine.stop().await.unwrap();
}

#[tokio::test]
async fn stop_is_not_blocked_by_open_websocket() {
    let engine = ServerEngine::new(addr(18111));
    engine.start().await.unwrap();

    let _s = open_ws(18111).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    timeout(Duration::from_secs(5), engine.stop())
        .await
        .expect("stop macet karena WebSocket masih terbuka")
        .unwrap();
    assert_eq!(engine.state().await, ServerState::Stopped);
}
