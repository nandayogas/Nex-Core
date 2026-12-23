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

async fn request(port: u16, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: 0\r\n");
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
async fn pairing_gives_read_only_token_and_cannot_change_nodes() {
    let port = 18180;
    let engine = ServerEngine::new(addr(port));
    engine.auth().setup("rahasia123").unwrap();
    let session = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    // Tanpa sesi, kode tidak boleh dibuat.
    let (code, _) = request(port, "POST", "/api/hub/pair", None).await;
    assert_eq!(code, 401);

    let (code, body) = request(port, "POST", "/api/hub/pair", Some(&session)).await;
    assert_eq!(code, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let real = v["code"].as_str().unwrap().to_string();
    let wrong = if real == "000000" { "111111" } else { "000000" };

    let (code, _) = request(port, "POST", &format!("/api/hub/pair/redeem?code={wrong}"), None).await;
    assert_eq!(code, 401);

    let (code, body) = request(port, "POST", &format!("/api/hub/pair/redeem?code={real}"), None).await;
    assert_eq!(code, 201, "{body}");
    let t: serde_json::Value = serde_json::from_str(&body).unwrap();
    let api_token = t["token"].as_str().unwrap().to_string();
    assert_eq!(t["read_only"], true);

    // Token pairing boleh membaca, tetapi tidak boleh mengubah daftar node.
    let (code, _) = request(port, "GET", "/api/hub/nodes", Some(&api_token)).await;
    assert_eq!(code, 200);
    let (code, _) = request(
        port,
        "POST",
        "/api/hub/nodes?name=Rumah&url=http://10.0.0.2:8080",
        Some(&api_token),
    )
    .await;
    assert_eq!(code, 401);

    // Kode hanya bisa dipakai sekali.
    let (code, _) = request(port, "POST", &format!("/api/hub/pair/redeem?code={real}"), None).await;
    assert_eq!(code, 404);

    engine.stop().await.unwrap();
}
