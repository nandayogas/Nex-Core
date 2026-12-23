use std::net::SocketAddr;

use nex_core::engine::ServerEngine;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter("info").init();

    // Default hanya loopback. Akses LAN diaktifkan lewat NEX_BIND,
    // misalnya NEX_BIND=0.0.0.0:8080, sampai Security Center siap.
    let bind = std::env::var("NEX_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let addr: SocketAddr = bind.parse().expect("NEX_BIND tidak valid");
    let db = std::env::var("NEX_DB").unwrap_or_else(|_| "nex.db".to_string());

    // HTTPS opsional: NEX_TLS=1 memakai sertifikat self-signed di folder tls/ di samping DB.
    let tls = std::env::var("NEX_TLS").map(|v| v == "1").unwrap_or(false);
    let engine = ServerEngine::with_db(addr, db)
        .expect("gagal membuka database log")
        .with_tls(tls);
    engine.start().await.expect("gagal start server");

    tokio::signal::ctrl_c().await.unwrap();
    engine.stop().await.unwrap();
}
