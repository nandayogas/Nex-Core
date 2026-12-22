use std::{net::SocketAddr, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{net::TcpStream, time::timeout};

/// Server yang di-bind ke 0.0.0.0 (semua antarmuka) juga bisa dihubungi lewat loopback.
/// Di HP, akses LAN memakai alamat IP Wi-Fi, bukan 0.0.0.0.
#[tokio::test]
async fn bind_all_interfaces_accepts_connections() {
    let addr: SocketAddr = "0.0.0.0:18130".parse().unwrap();
    let engine = ServerEngine::new(addr);
    engine.start().await.unwrap();

    let conn = timeout(Duration::from_secs(5), TcpStream::connect("127.0.0.1:18130"))
        .await
        .expect("koneksi timeout")
        .expect("koneksi ditolak");
    drop(conn);

    let snap = engine.snapshot().await;
    assert_eq!(snap.addr, "0.0.0.0:18130");
    engine.stop().await.unwrap();
}
