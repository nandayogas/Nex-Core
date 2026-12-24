use nex_core::bridge;

// Satu fungsi saja: engine di bridge adalah singleton per proses,
// jadi urutan skenario harus berurutan agar tes tidak saling mengganggu.
#[test]
fn bridge_lifecycle_and_json() {
    let dir = std::env::temp_dir().join(format!("nex-bridge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("nex.db");
    std::env::set_var("NEX_DB", &db);

    assert!(bridge::status_json().contains("STOPPED"));
    assert_eq!(bridge::logs_json(), "[]");

    assert!(bridge::start("alamat-salah").is_err());

    bridge::start("127.0.0.1:18090").unwrap();
    assert!(bridge::status_json().contains("\"state\":\"RUNNING\""));
    assert!(bridge::logs_json().contains("server RUNNING"));

    assert!(bridge::start("127.0.0.1:18090").is_err());

    bridge::stop().unwrap();
    assert!(bridge::status_json().contains("\"state\":\"STOPPED\""));

    // Setelah restore, engine lama harus dibuang supaya database baru yang dibuka.
    let zip = dir.join("backup.zip");
    let zip = zip.to_str().unwrap();
    bridge::backup_export(zip, "rahasia-backup").unwrap();
    bridge::backup_import(zip, "rahasia-backup").unwrap();
    assert_eq!(bridge::logs_json(), "[]");
    bridge::start("127.0.0.1:18090").unwrap();
    bridge::stop().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
