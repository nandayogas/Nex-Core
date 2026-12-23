//! Tes HTTP untuk route Fase 3: pencarian, analitik, dan pindah file.
//! Memakai port 18190 (tidak dipakai tes lain).

use std::{fs, net::SocketAddr, path::PathBuf, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const PORT: u16 = 18190;

fn addr() -> SocketAddr {
    format!("127.0.0.1:{PORT}").parse().unwrap()
}

/// Kirim request dengan body opsional. Mengembalikan (status, body).
async fn send(method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();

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
async fn search_analytics_and_move_over_http() {
    let root: PathBuf =
        std::env::temp_dir().join(format!("nex-storage-http-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);

    let engine = ServerEngine::new(addr()).with_storage_root(&root).unwrap();
    fs::create_dir_all(root.join("foto")).unwrap();
    fs::write(root.join("foto/Liburan.jpg"), b"abc").unwrap(); // 3 byte
    fs::write(root.join("catatan.txt"), b"halo").unwrap(); // 4 byte
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    // --- Pencarian ---
    let (code, _) = send("GET", "/api/storage/search?q=liburan", None, b"").await;
    assert_eq!(code, 401, "pencarian harus butuh login");

    let (code, body) = send("GET", "/api/storage/search?q=LIBURAN", Some(&token), b"").await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"path\":\"foto/Liburan.jpg\""), "{body}");

    // Path keluar root ditolak.
    let (code, _) = send("GET", "/api/storage/search?q=x&path=..", Some(&token), b"").await;
    assert_eq!(code, 400);

    // --- Analitik ---
    let (code, _) = send("GET", "/api/storage/analytics", None, b"").await;
    assert_eq!(code, 401, "analitik harus butuh login");

    let (code, body) = send("GET", "/api/storage/analytics", Some(&token), b"").await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"total_bytes\":7"), "{body}");
    assert!(body.contains("\"truncated\":false"), "{body}");
    // Urut dari terbesar: catatan.txt (4 byte) sebelum folder foto (3 byte).
    let pos_txt = body.find("catatan.txt").unwrap();
    let pos_foto = body.find("\"foto\"").unwrap();
    assert!(pos_txt < pos_foto, "urut dari terbesar: {body}");

    // --- Pindah ---
    let (code, _) = send(
        "POST",
        "/api/storage/move?from=catatan.txt&to=foto%2Fcatatan.txt",
        None,
        b"",
    )
    .await;
    assert_eq!(code, 401, "pindah harus butuh login");

    let (code, body) = send(
        "POST",
        "/api/storage/move?from=catatan.txt&to=foto%2Fcatatan.txt",
        Some(&token),
        b"",
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert!(root.join("foto/catatan.txt").exists());
    assert!(!root.join("catatan.txt").exists());

    // Tujuan sudah ada: ditolak, tidak menimpa.
    fs::write(root.join("sisa.txt"), b"baru").unwrap();
    fs::write(root.join("foto/sisa.txt"), b"lama").unwrap();
    let (code, _) = send(
        "POST",
        "/api/storage/move?from=sisa.txt&to=foto%2Fsisa.txt",
        Some(&token),
        b"",
    )
    .await;
    assert_eq!(code, 409);
    assert_eq!(fs::read(root.join("foto/sisa.txt")).unwrap(), b"lama");

    // Path keluar root ditolak.
    let (code, _) = send(
        "POST",
        "/api/storage/move?from=foto%2Fcatatan.txt&to=..%2Fluar.txt",
        Some(&token),
        b"",
    )
    .await;
    assert_eq!(code, 400);

    engine.stop().await.unwrap();
    let _ = fs::remove_dir_all(&root);
}
