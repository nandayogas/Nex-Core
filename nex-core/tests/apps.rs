use std::{fs, net::SocketAddr, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const PORT: u16 = 18240;

async fn send(method: &str, path: &str, token: Option<&str>, body: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if let Some(b) = body {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        ));
    }
    req.push_str("\r\n");
    if let Some(b) = body {
        req.push_str(b);
    }
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    timeout(Duration::from_secs(5), s.read_to_end(&mut buf)).await.unwrap().unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
}

fn field(body: &str, key: &str) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(body).unwrap()[key].clone()
}

fn app_status(list: &str, id: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(list).unwrap();
    v["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn app_lifecycle_keeps_user_data() {
    let root = std::env::temp_dir().join(format!("nex-apps-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let addr: SocketAddr = format!("127.0.0.1:{PORT}").parse().unwrap();
    let engine = ServerEngine::new(addr).with_storage_root(&root).unwrap();
    let media = engine.storage().root().join("media");
    fs::create_dir_all(&media).unwrap();
    fs::write(media.join("lagu.mp3"), b"0123").unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let t = Some(token.as_str());

    // Daftar butuh login.
    assert_eq!(send("GET", "/api/apps", None, None).await.0, 401);
    let (code, list) = send("GET", "/api/apps", t, None).await;
    assert_eq!(code, 200, "{list}");
    assert_eq!(app_status(&list, "media_server"), "running", "{list}");
    assert_eq!(app_status(&list, "web_server"), "running", "{list}");

    // Lepas: status uninstalled, route media ditolak, file tetap ada.
    let (code, body) = send("POST", "/api/apps/uninstall", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "status"), "uninstalled", "{body}");
    assert_eq!(send("GET", "/api/media/list", t, None).await.0, 503);
    assert!(media.join("lagu.mp3").exists(), "file pengguna tidak boleh hilang");

    // Pasang lagi: kembali running dan route hidup.
    let (code, body) = send("POST", "/api/apps/install", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "status"), "running", "{body}");
    assert_eq!(send("GET", "/api/media/list", t, None).await.0, 200);

    // Stop lalu start.
    let (code, body) = send("POST", "/api/apps/stop", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "status"), "stopped", "{body}");
    assert_eq!(send("GET", "/api/media/list", t, None).await.0, 503);

    let (code, body) = send("POST", "/api/apps/start", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "status"), "running", "{body}");

    // Restart tetap berakhir running.
    let (code, body) = send("POST", "/api/apps/restart", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "status"), "running", "{body}");

    // Aplikasi inti tidak bisa dilepas atau dimatikan.
    let (code, _) = send("POST", "/api/apps/uninstall", t, Some(r#"{"id":"web_server"}"#)).await;
    assert_eq!(code, 400);
    let (code, _) = send("POST", "/api/apps/stop", t, Some(r#"{"id":"database"}"#)).await;
    assert_eq!(code, 400);

    // Start aplikasi yang belum dipasang ditolak. Id tidak dikenal memberi 404.
    send("POST", "/api/apps/uninstall", t, Some(r#"{"id":"media_server"}"#)).await;
    let (code, _) = send("POST", "/api/apps/start", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 409);
    let (code, _) = send("POST", "/api/apps/start", t, Some(r#"{"id":"tidak_ada"}"#)).await;
    assert_eq!(code, 404);

    // Update: tidak ada versi lain, jadi tidak ada yang diunduh.
    let (code, body) = send("POST", "/api/apps/update", t, Some(r#"{"id":"media_server"}"#)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(field(&body, "updated"), serde_json::Value::Bool(false), "{body}");

    engine.stop().await.unwrap();
    let _ = fs::remove_dir_all(&root);
}
