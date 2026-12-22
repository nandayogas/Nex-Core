use nex_core::bridge;

// Satu fungsi saja: engine di bridge adalah singleton per proses,
// jadi urutan skenario harus berurutan agar tes tidak saling mengganggu.
#[test]
fn bridge_lifecycle_and_json() {
    let db = std::env::temp_dir().join(format!("nex-bridge-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db);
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
}
