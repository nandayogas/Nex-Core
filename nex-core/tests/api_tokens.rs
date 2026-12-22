use std::{net::SocketAddr, path::PathBuf, time::Duration};

use nex_core::{auth::TokenError, engine::ServerEngine};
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

#[test]
fn token_rules() {
    let engine = ServerEngine::new(addr(18160));
    let auth = engine.auth();
    assert_eq!(auth.create_api_token("  ", 30), Err(TokenError::InvalidName));
    assert_eq!(auth.create_api_token("a", 0), Err(TokenError::InvalidDays));
    assert_eq!(auth.create_api_token("a", 366), Err(TokenError::InvalidDays));

    let (id, token) = auth.create_api_token("laptop", 30).unwrap();
    assert!(auth.validate_api_token(&token));
    assert!(!auth.validate_api_token("nex_salah"));
    assert_eq!(auth.list_api_tokens().unwrap().len(), 1);

    assert_eq!(auth.revoke_api_token(id), Ok(true));
    assert_eq!(auth.revoke_api_token(id), Ok(false));
    assert!(!auth.validate_api_token(&token));
}

#[tokio::test]
async fn api_token_is_read_only_over_http() {
    let root: PathBuf = std::env::temp_dir().join(format!("nex-token-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let engine = ServerEngine::new(addr(18161)).with_storage_root(&root).unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let session = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();

    let (code, body) = request(18161, "POST", "/api/tokens", Some(&session), "{\"name\":\"tes\"}").await;
    assert_eq!(code, 201, "{body}");
    let start = body.find("\"token\":\"").unwrap() + 9;
    let api = body[start..].split('"').next().unwrap().to_string();

    let (code, _) = request(18161, "GET", "/api/status", Some(&api), "").await;
    assert_eq!(code, 200);
    let (code, _) = request(18161, "POST", "/api/files/mkdir?path=x", Some(&api), "").await;
    assert_eq!(code, 401);
    let (code, _) = request(18161, "GET", "/api/tokens", Some(&api), "").await;
    assert_eq!(code, 401);

    let (code, body) = request(18161, "GET", "/api/requests", Some(&session), "").await;
    assert_eq!(code, 200);
    assert!(body.contains("/api/status"), "{body}");
    let (code, _) = request(18161, "GET", "/api/docs", Some(&api), "").await;
    assert_eq!(code, 200);

    engine.stop().await.unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
