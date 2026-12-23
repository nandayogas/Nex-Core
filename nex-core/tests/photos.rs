use std::{net::SocketAddr, path::PathBuf, time::Duration};

use nex_core::{
    engine::ServerEngine,
    photos::{PhotoStore, MAX_VERSIONS},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nex-p4-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Request HTTP dengan body biner. Mengembalikan (status, body teks).
async fn request(port: u16, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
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

fn jpeg(tail: &[u8]) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0];
    v.extend_from_slice(tail);
    v
}

#[test]
fn store_lists_by_album_and_name() {
    let s = PhotoStore::in_memory().unwrap();
    s.insert("photos/liburan/pantai.jpg", "aa", 10, 1).unwrap();
    s.insert("photos/liburan/gunung.png", "bb", 20, 2).unwrap();
    s.insert("photos/kerja/rapat.jpg", "cc", 30, 3).unwrap();

    assert_eq!(s.list("liburan", "", 10).unwrap().len(), 2);
    assert_eq!(s.list("", "", 10).unwrap().len(), 3);
    let hit = s.list("", "PANTAI", 10).unwrap();
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].path, "photos/liburan/pantai.jpg");
    assert!(s.by_sha("bb").unwrap().is_some());
}

#[test]
fn versions_are_capped_and_pruned_paths_returned() {
    let s = PhotoStore::in_memory().unwrap();
    let id = s.insert("photos/a/x.jpg", "v0", 1, 0).unwrap();
    let mut pruned_total = Vec::new();
    for i in 1..=(MAX_VERSIONS + 2) {
        let rel = format!("photos/.versions/{id}-{i}.jpg");
        let removed = s
            .add_version(id, &rel, &format!("v{i}"), 1, i)
            .unwrap();
        pruned_total.extend(removed);
    }
    assert_eq!(s.versions(id).unwrap().len(), MAX_VERSIONS as usize);
    assert_eq!(pruned_total.len(), 2);
    // Versi terbaru tetap ada, yang paling lama yang dibuang.
    assert_eq!(s.versions(id).unwrap()[0].sha256, format!("v{}", MAX_VERSIONS + 2));
}

#[tokio::test]
async fn upload_creates_detects_duplicates_and_versions() {
    let dir = fresh_dir("upload");
    let engine = ServerEngine::new(addr(18170))
        .with_storage_root(&dir)
        .unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let port = 18170;

    let first = jpeg(b"isi-pertama");
    let (code, body) = request(port, "POST", "/api/photo/upload?album=liburan&name=a.jpg", Some(&token), &first).await;
    assert_eq!(code, 201, "{body}");
    assert!(body.contains("\"created\""));

    // Isi sama, nama lain: dianggap duplikat.
    let (code, body) = request(port, "POST", "/api/photo/upload?album=liburan&name=salinan.jpg", Some(&token), &first).await;
    assert_eq!(code, 200);
    assert!(body.contains("\"duplicate\""));

    // Nama sama, isi berbeda: versi lama disimpan.
    let second = jpeg(b"isi-kedua");
    let (code, body) = request(port, "POST", "/api/photo/upload?album=liburan&name=a.jpg", Some(&token), &second).await;
    assert_eq!(code, 201);
    assert!(body.contains("\"versioned\""));

    let (code, body) = request(port, "GET", "/api/photo/list?album=liburan", Some(&token), &[]).await;
    assert_eq!(code, 200);
    assert!(body.contains("a.jpg"));

    engine.stop().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn upload_rejects_non_images_and_bad_names_and_requires_login() {
    let dir = fresh_dir("reject");
    let engine = ServerEngine::new(addr(18171))
        .with_storage_root(&dir)
        .unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let port = 18171;

    let (code, _) = request(port, "POST", "/api/photo/upload?album=a&name=x.jpg", None, &jpeg(b"x")).await;
    assert_eq!(code, 401);

    let (code, _) = request(port, "POST", "/api/photo/upload?album=a&name=x.jpg", Some(&token), b"<html>bukan</html>").await;
    assert_eq!(code, 415);

    let (code, _) = request(port, "POST", "/api/photo/upload?album=a&name=..%2Fx.jpg", Some(&token), &jpeg(b"x")).await;
    assert_eq!(code, 400);

    engine.stop().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn deleted_file_can_be_uploaded_again() {
    let dir = fresh_dir("hilang");
    let engine = ServerEngine::new(addr(18172))
        .with_storage_root(&dir)
        .unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let img = jpeg(b"foto");
    let a = "/api/photo/upload?album=a&name=x.jpg";
    let b = "/api/photo/upload?album=a&name=y.jpg";

    let (code, body) = request(18172, "POST", a, Some(&token), &img).await;
    assert_eq!(code, 201, "{body}");

    // Nama sama setelah file dihapus: harus tersimpan lagi, bukan "unchanged".
    std::fs::remove_file(dir.join("photos/a/x.jpg")).unwrap();
    let (code, body) = request(18172, "POST", a, Some(&token), &img).await;
    assert_eq!(code, 201, "{body}");
    assert!(dir.join("photos/a/x.jpg").is_file());

    // Nama lain setelah file dihapus: bukan duplikat.
    std::fs::remove_file(dir.join("photos/a/x.jpg")).unwrap();
    let (code, body) = request(18172, "POST", b, Some(&token), &img).await;
    assert_eq!(code, 201, "{body}");
    assert!(dir.join("photos/a/y.jpg").is_file());

    engine.stop().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
