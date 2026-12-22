use std::{fs, net::SocketAddr, path::PathBuf, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

async fn request(port: u16, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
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

#[tokio::test]
async fn files_need_login_and_stay_inside_root() {
    let root: PathBuf = std::env::temp_dir().join(format!("nex-files-http-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);

    let engine = ServerEngine::new(addr(18140)).with_storage_root(&root).unwrap();
    fs::write(engine.storage().root().join("halo.txt"), b"halo").unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    // Tanpa token: ditolak.
    let (code, _) = request(18140, "GET", "/api/files", None).await;
    assert_eq!(code, 401);

    // Dengan token: daftar isi root.
    let (code, body) = request(18140, "GET", "/api/files", Some(&token)).await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("halo.txt"), "{body}");

    // Path keluar root ditolak.
    let (code, _) = request(18140, "GET", "/api/files?path=../x", Some(&token)).await;
    assert_eq!(code, 400);

    // Pemakaian penyimpanan.
    let (code, body) = request(18140, "GET", "/api/storage", Some(&token)).await;
    assert_eq!(code, 200);
    assert!(body.contains("\"used_bytes\":4"), "{body}");

    engine.stop().await.unwrap();
    let _ = fs::remove_dir_all(&root);
}
