use std::{net::SocketAddr, path::PathBuf};

use nex_core::engine::{ServerEngine, ServerState};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

fn temp_db(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("nex-test-{}-{}.db", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

#[tokio::test]
async fn logs_survive_restart() {
    let db = temp_db("restart");

    {
        let first = ServerEngine::with_db(addr(18100), &db).unwrap();
        first.start().await.unwrap();
        first.stop().await.unwrap();
    }

    // Engine baru membaca database yang sama.
    let second = ServerEngine::with_db(addr(18100), &db).unwrap();
    let before = second.logs().len();
    assert!(before >= 3, "riwayat dari run pertama harus termuat");
    assert!(second.logs().iter().any(|e| e.message.contains("RUNNING")));
    assert!(second.logs().iter().any(|e| e.message.contains("STOPPED")));

    second.start().await.unwrap();
    second.stop().await.unwrap();
    assert_eq!(second.state().await, ServerState::Stopped);
    assert!(second.logs().len() > before, "run kedua harus menambah log");
}

#[tokio::test]
async fn invalid_db_path_is_reported() {
    // Direktori yang tidak ada: SQLite tidak bisa membuat file di sini.
    let result = ServerEngine::with_db(addr(18101), "/nonexistent-dir-nex/x.db");
    assert!(result.is_err());
}
