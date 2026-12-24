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

/// Request HTTP sederhana. Mengembalikan (status, body).
async fn request(port: u16, path: &str, token: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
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
async fn metrics_endpoint_requires_session() {
    let engine = ServerEngine::new(addr(18160));
    engine.auth().setup("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, _) = request(18160, "/api/dashboard/metrics", None).await;
    assert_eq!(code, 401);
    engine.stop().await.unwrap();
}

#[tokio::test]
async fn metrics_endpoint_returns_current_and_history() {
    let engine = ServerEngine::new(addr(18161));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, body) = request(18161, "/api/dashboard/metrics", Some(&token)).await;
    assert_eq!(code, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["current"]["state"], "RUNNING");
    assert!(v["current"]["power"].is_object());
    assert!(v["history"].is_array());
    assert_eq!(v["history"].as_array().unwrap().len(), 1);
    engine.stop().await.unwrap();
}

#[tokio::test]
async fn history_is_throttled_to_one_point_per_gap() {
    let engine = ServerEngine::new(addr(18162));
    engine.snapshot().await;
    engine.snapshot().await;
    engine.snapshot().await;
    assert_eq!(engine.history().len(), 1);
}

#[tokio::test]
async fn health_endpoint_reports_each_service_and_disabled_state() {
    use nex_core::services::ServiceId;

    let engine = ServerEngine::new(addr(18163));
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, _) = request(18163, "/api/dashboard/health", None).await;
    assert_eq!(code, 401);

    let (code, body) = request(18163, "/api/dashboard/health", Some(&token)).await;
    assert_eq!(code, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let items = v["services"].as_array().unwrap();
    assert_eq!(items.len(), 6);
    let status_of = |id: &str| {
        items
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["status"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(status_of("database"), "ok");
    assert_eq!(status_of("web_server"), "ok");
    assert_eq!(status_of("api_server"), "ok");

    engine
        .services()
        .set_enabled(ServiceId::FileServer, false)
        .unwrap();
    let (_, body) = request(18163, "/api/dashboard/health", Some(&token)).await;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let file = v["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "file_server")
        .unwrap()
        .clone();
    assert_eq!(file["status"], "stopped");
    assert_eq!(file["enabled"], false);

    engine.stop().await.unwrap();
}
