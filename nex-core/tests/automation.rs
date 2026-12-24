use std::{fs, net::SocketAddr, time::Duration};

use nex_core::engine::ServerEngine;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const PORT: u16 = 18250;

async fn send(
    method: &str,
    path: &str,
    token: Option<&str>,
    extra_headers: &str,
    body: Option<&str>,
) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str(extra_headers);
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

#[tokio::test]
async fn automation_schedule_webhook_and_backup() {
    let root = std::env::temp_dir().join(format!("nex-auto-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let addr: SocketAddr = format!("127.0.0.1:{PORT}").parse().unwrap();
    let engine = ServerEngine::with_db(addr, root.join("nex.db")).unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let t = Some(token.as_str());

    // Daftar butuh login.
    assert_eq!(send("GET", "/api/automations", None, "", None).await.0, 401);

    // Password backup minimal 8 karakter.
    let (code, _) = send("POST", "/api/automations/backup-password", t, "", Some(r#"{"password":"pendek"}"#)).await;
    assert_eq!(code, 400);
    let (code, _) = send("POST", "/api/automations/backup-password", t, "", Some(r#"{"password":"rahasia-backup"}"#)).await;
    assert_eq!(code, 200);

    // Backup terjadwal tidak boleh di bawah 5 menit.
    let (code, _) = send(
        "POST", "/api/automations", t, "",
        Some(r#"{"name":"Cepat","kind":"schedule","action":"backup","interval_s":60}"#),
    ).await;
    assert_eq!(code, 400);

    let (code, body) = send(
        "POST", "/api/automations", t, "",
        Some(r#"{"name":"Backup harian","kind":"schedule","action":"backup","interval_s":300}"#),
    ).await;
    assert_eq!(code, 200, "{body}");
    let backup_id = serde_json::from_str::<serde_json::Value>(&body).unwrap()["id"].as_i64().unwrap();

    // Webhook untuk restart aplikasi. Hanya aplikasi yang bisa dimatikan.
    let (code, body) = send(
        "POST", "/api/automations", t, "",
        Some(r#"{"name":"Restart media","kind":"webhook","action":"restart_app","target":"media_server"}"#),
    ).await;
    assert_eq!(code, 200, "{body}");
    let created: serde_json::Value = serde_json::from_str(&body).unwrap();
    let hook_id = created["id"].as_i64().unwrap();
    let secret = created["secret"].as_str().unwrap().to_string();
    let (code, _) = send(
        "POST", "/api/automations", t, "",
        Some(r#"{"name":"Restart web","kind":"webhook","action":"restart_app","target":"web_server"}"#),
    ).await;
    assert_eq!(code, 400);

    // Daftar tidak pernah memuat rahasia, hash, atau password backup.
    let (code, list) = send("GET", "/api/automations", t, "", None).await;
    assert_eq!(code, 200, "{list}");
    assert!(!list.contains(&secret), "rahasia webhook tidak boleh bocor");
    assert!(!list.contains("secret_hash"), "{list}");
    assert!(!list.contains("rahasia-backup"), "{list}");
    assert!(list.contains("\"has_secret\":true"), "{list}");
    assert!(list.contains("\"backup_password_set\":true"), "{list}");

    // Webhook: rahasia salah ditolak, rahasia benar diterima dengan 202.
    let wrong = "X-Nex-Secret: salah\r\n";
    let (code, _) = send("POST", &format!("/api/automations/webhook/{hook_id}"), None, wrong, None).await;
    assert_eq!(code, 401);
    let right = format!("X-Nex-Secret: {secret}\r\n");
    let (code, body) = send("POST", &format!("/api/automations/webhook/{hook_id}"), None, &right, None).await;
    assert_eq!(code, 202, "{body}");

    // Hasil webhook dicatat di riwayat setelah aksi selesai di latar belakang.
    let mut seen = false;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, runs) = send("GET", "/api/automations/runs", t, "", None).await;
        if runs.contains("\"trigger\":\"webhook\"") {
            seen = true;
            break;
        }
    }
    assert!(seen, "riwayat webhook tidak muncul");

    // Backup manual benar-benar membuat berkas di folder backups, bukan di penyimpanan.
    let (code, body) = send("POST", "/api/automations/run", t, "", Some(&format!(r#"{{"id":{backup_id}}}"#))).await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"ok\":true"), "{body}");
    let backups = root.join("backups");
    let zips: Vec<_> = fs::read_dir(&backups)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".zip"))
        .collect();
    assert_eq!(zips.len(), 1, "harus ada satu berkas backup");
    assert!(zips[0].metadata().unwrap().len() > 0);

    // Hapus dan nonaktifkan.
    let (code, _) = send("POST", "/api/automations/toggle", t, "", Some(&format!(r#"{{"id":{backup_id},"enabled":false}}"#))).await;
    assert_eq!(code, 200);
    let (code, _) = send("POST", "/api/automations/delete", t, "", Some(&format!(r#"{{"id":{backup_id}}}"#))).await;
    assert_eq!(code, 200);
    let (code, _) = send("POST", "/api/automations/delete", t, "", Some(&format!(r#"{{"id":{backup_id}}}"#))).await;
    assert_eq!(code, 404);

    engine.stop().await.unwrap();
    let _ = fs::remove_dir_all(&root);
}
