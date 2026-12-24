use std::{fs, net::SocketAddr, time::Duration};

use nex_core::{engine::ServerEngine, media::{parse_range, ByteRange}};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const PORT: u16 = 18230;

async fn request(method: &str, path: &str, token: Option<&str>, range: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if let Some(r) = range {
        req.push_str(&format!("Range: {r}\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    timeout(Duration::from_secs(5), s.read_to_end(&mut buf)).await.unwrap().unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
}

#[test]
fn range_header_forms() {
    assert_eq!(parse_range(None, 10), ByteRange::Full);
    assert_eq!(parse_range(Some("bytes=2-4"), 10), ByteRange::Partial(2, 4));
    assert_eq!(parse_range(Some("bytes=7-"), 10), ByteRange::Partial(7, 9));
    assert_eq!(parse_range(Some("bytes=-3"), 10), ByteRange::Partial(7, 9));
    assert_eq!(parse_range(Some("bytes=10-"), 10), ByteRange::Unsatisfiable);
    assert_eq!(parse_range(Some("bytes=0-"), 0), ByteRange::Unsatisfiable);
}

#[tokio::test]
async fn scan_ticket_and_stream() {
    let root = std::env::temp_dir().join(format!("nex-media-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let addr: SocketAddr = format!("127.0.0.1:{PORT}").parse().unwrap();
    let engine = ServerEngine::new(addr).with_storage_root(&root).unwrap();
    let media = engine.storage().root().join("media");
    fs::create_dir_all(&media).unwrap();
    fs::write(media.join("lagu.mp3"), b"0123456789").unwrap();
    fs::write(media.join("Film Contoh (2019).mp4"), b"VIDEODATA").unwrap();
    fs::write(media.join("Film Contoh (2019).srt"), "1\n00:00:01,000 --> 00:00:03,500\nHalo\n").unwrap();
    fs::write(media.join("Film Contoh (2019).jpg"), b"JPGDATA").unwrap();
    // Di luar folder media: tidak boleh diindeks.
    fs::write(engine.storage().root().join("luar.mp4"), b"x").unwrap();
    fs::write(engine.storage().root().join("catatan.txt"), b"x").unwrap();
    engine.auth().setup("rahasia123").unwrap();
    let token = engine.auth().login("rahasia123").unwrap();
    engine.start().await.unwrap();
    let t = Some(token.as_str());

    assert_eq!(request("GET", "/api/media/list", None, None).await.0, 401);
    let (code, body) = request("POST", "/api/media/scan", t, None).await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"found\":2"), "{body}");

    // Judul dan tahun dari nama file, dan pencarian lewat judul.
    let found = engine.media().list("", "contoh").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Film Contoh");
    assert_eq!(found[0].year, Some(2019));
    assert_eq!(found[0].poster_path.as_deref(), Some("media/Film Contoh (2019).jpg"));
    assert_eq!(found[0].subtitle_path.as_deref(), Some("media/Film Contoh (2019).srt"));

    // Audio: stream dengan Range.
    let audio = engine.media().list("audio", "").unwrap()[0].id;
    let (code, body) = request("POST", &format!("/api/media/ticket?id={audio}"), t, None).await;
    assert_eq!(code, 200, "{body}");
    let url = serde_json::from_str::<serde_json::Value>(&body).unwrap()["url_path"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(request("GET", &url, None, None).await, (200, "0123456789".to_string()));
    assert_eq!(request("GET", &url, None, Some("bytes=2-4")).await, (206, "234".to_string()));
    assert_eq!(request("GET", &url, None, Some("bytes=99-")).await.0, 416);
    assert_eq!(request("GET", "/api/media/stream?ticket=salah", None, None).await.0, 401);

    // Video: poster dan subtitle lewat tiket yang sama.
    let video = found[0].id;
    let (code, body) = request("POST", &format!("/api/media/ticket?id={video}"), t, None).await;
    assert_eq!(code, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let poster = json["poster_url"].as_str().unwrap().to_string();
    let subtitle = json["subtitle_url"].as_str().unwrap().to_string();
    assert_eq!(request("GET", &poster, None, None).await, (200, "JPGDATA".to_string()));
    let (code, vtt) = request("GET", &subtitle, None, None).await;
    assert_eq!(code, 200);
    assert!(vtt.starts_with("WEBVTT"), "{vtt}");
    assert!(vtt.contains("00:00:01.000 --> 00:00:03.500"), "{vtt}");

    // Logout mencabut semua tiket.
    engine.auth().logout(&token).unwrap();
    assert_eq!(request("GET", &url, None, None).await.0, 401);
    assert_eq!(request("GET", &subtitle, None, None).await.0, 401);

    engine.stop().await.unwrap();
    let _ = fs::remove_dir_all(&root);
}
