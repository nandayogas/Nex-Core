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

async fn start(port: u16) -> (ServerEngine, String) {
    let engine = ServerEngine::new(addr(port));
    engine.auth().setup("rahasia123").unwrap();
    let session = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    (engine, session)
}

#[tokio::test]
async fn database_set_list_delete_over_http() {
    let (engine, s) = start(18471).await;
    let t = Some(s.as_str());

    let (code, _) = request(18471, "GET", "/api/db", None, "").await;
    assert_eq!(code, 401);

    let item = r#"{"collection":"catatan","key":"satu","value":{"isi":"halo"}}"#;
    let (code, body) = request(18471, "POST", "/api/db/set", t, item).await;
    assert_eq!(code, 200, "{body}");

    let (code, body) = request(18471, "GET", "/api/db", t, "").await;
    assert_eq!(code, 200);
    assert!(body.contains("catatan"), "{body}");

    let (code, body) = request(18471, "GET", "/api/db/items?collection=catatan", t, "").await;
    assert_eq!(code, 200);
    assert!(body.contains("satu") && body.contains("halo"), "{body}");

    let key = r#"{"collection":"catatan","key":"satu"}"#;
    let (code, _) = request(18471, "POST", "/api/db/delete", t, key).await;
    assert_eq!(code, 200);
    let (code, _) = request(18471, "POST", "/api/db/delete", t, key).await;
    assert_eq!(code, 404);

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn docs_and_request_log_require_login_and_hide_query() {
    let (engine, s) = start(18472).await;
    let t = Some(s.as_str());

    for path in ["/api/docs", "/api/requests"] {
        let (code, _) = request(18472, "GET", path, None, "").await;
        assert_eq!(code, 401, "{path}");
    }

    let (code, body) = request(18472, "GET", "/api/docs", t, "").await;
    assert_eq!(code, 200);
    assert!(body.contains("/api/status"), "{body}");

    request(18472, "GET", "/api/status?rahasia=jangan-dicatat", t, "").await;
    let (code, body) = request(18472, "GET", "/api/requests", t, "").await;
    assert_eq!(code, 200);
    assert!(body.contains("/api/status"), "{body}");
    assert!(!body.contains("jangan-dicatat"), "{body}");

    engine.stop().await.unwrap();
}
