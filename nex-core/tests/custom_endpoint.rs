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

async fn request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !body.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
    }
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
    let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let payload = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, payload)
}

#[tokio::test]
async fn custom_endpoint_serves_stored_json_with_login() {
    let engine = ServerEngine::new(addr(18473));
    engine.auth().setup("rahasia123").unwrap();
    let session = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let t = Some(session.as_str());

    let item = r#"{"collection":"endpoints","key":"halo","value":{"pesan":"hai"}}"#;
    let (code, body) = request(18473, "POST", "/api/db/set", t, item).await;
    assert_eq!(code, 200, "{body}");

    let (code, _) = request(18473, "GET", "/api/custom/halo", None, "").await;
    assert_eq!(code, 401);

    let (code, body) = request(18473, "GET", "/api/custom/halo", t, "").await;
    assert_eq!(code, 200);
    assert!(body.contains("\"pesan\""), "{body}");

    let (code, _) = request(18473, "GET", "/api/custom/tidak-ada", t, "").await;
    assert_eq!(code, 404);

    engine.stop().await.unwrap();
}
