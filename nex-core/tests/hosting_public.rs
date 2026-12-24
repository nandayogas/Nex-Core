//! Tes penyimpanan Phase 1 hosting publik: konfigurasi hostname, hitungan kunjungan,
//! riwayat deploy, dan migrasi aditif pada database yang sudah berisi data.

use std::path::PathBuf;

use nex_core::sites::{SiteError, SiteStore};

fn temp_db(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("nex-public-{tag}-{nanos}.db"))
}

#[test]
fn public_config_requires_an_existing_site() {
    let s = SiteStore::in_memory().unwrap();
    assert_eq!(
        s.set_public("tidak-ada", "nayze.cc", "https").unwrap_err(),
        SiteError::NotFound
    );
}

#[test]
fn public_config_can_be_set_and_updated() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    s.set_public("kopi", "nayze.cc", "https").unwrap();
    s.set_public("kopi", "kopi.nayze.cc", "http").unwrap();
    let all = s.public_all().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].public_host, "kopi.nayze.cc");
    assert_eq!(all[0].scheme, "http");
}

#[test]
fn invalid_host_or_scheme_is_rejected() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    assert_eq!(
        s.set_public("kopi", "localhost", "https").unwrap_err(),
        SiteError::InvalidName
    );
    assert_eq!(
        s.set_public("kopi", "nayze.cc", "ftp").unwrap_err(),
        SiteError::InvalidName
    );
}

#[test]
fn one_public_hostname_belongs_to_one_site() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    s.create("portfolio").unwrap();
    s.set_public("kopi", "nayze.cc", "https").unwrap();
    assert_eq!(
        s.set_public("portfolio", "nayze.cc", "https").unwrap_err(),
        SiteError::Exists
    );
    // Situs yang sama boleh menyimpan ulang hostname miliknya sendiri.
    s.set_public("kopi", "nayze.cc", "https").unwrap();
}

#[test]
fn removing_public_config_and_deleting_site_clear_it() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    s.create("portfolio").unwrap();
    s.set_public("kopi", "nayze.cc", "https").unwrap();
    s.set_public("portfolio", "portfolio.nayze.cc", "https").unwrap();

    s.remove_public("kopi").unwrap();
    assert_eq!(s.remove_public("kopi").unwrap_err(), SiteError::NotFound);

    s.delete("portfolio").unwrap();
    assert!(s.public_all().unwrap().is_empty());
}

#[test]
fn access_count_counts_only_that_site() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    s.create("portfolio").unwrap();
    for _ in 0..3 {
        s.record_access("kopi", "/", 200, "192.168.1.5").unwrap();
    }
    s.record_access("portfolio", "/", 200, "192.168.1.6").unwrap();
    assert_eq!(s.access_count("kopi").unwrap(), 3);
    assert_eq!(s.access_count("portfolio").unwrap(), 1);
}

#[test]
fn deploy_history_is_newest_first() {
    let s = SiteStore::in_memory().unwrap();
    s.create("kopi").unwrap();
    s.record_deploy("kopi", "github", "ok", "pertama").unwrap();
    s.record_deploy("kopi", "github", "error", "kedua").unwrap();
    let events = s.deploy_events("kopi", 10).unwrap();
    assert_eq!(events[0].message, "kedua");
    assert_eq!(events[1].message, "pertama");
    assert_eq!(s.last_deploy("kopi").unwrap().unwrap().status, "error");
    assert!(s.last_deploy("tidak-ada").unwrap().is_none());
}

#[test]
fn reopening_an_existing_database_keeps_all_data() {
    let path = temp_db("migrasi");
    {
        let s = SiteStore::open(&path).unwrap();
        s.create("kopi").unwrap();
        s.add_domain("kopi", "kopi.example.com").unwrap();
        s.set_public("kopi", "nayze.cc", "https").unwrap();
        s.record_access("kopi", "/", 200, "192.168.1.5").unwrap();
        s.record_deploy("kopi", "github", "ok", "awal").unwrap();
    }
    // Membuka ulang menjalankan semua migrasi `IF NOT EXISTS` lagi. Tidak boleh menghapus data.
    let s = SiteStore::open(&path).unwrap();
    assert_eq!(s.domains("kopi").unwrap(), vec!["kopi.example.com".to_string()]);
    assert_eq!(s.public_all().unwrap()[0].public_host, "nayze.cc");
    assert_eq!(s.access_count("kopi").unwrap(), 1);
    assert_eq!(s.last_deploy("kopi").unwrap().unwrap().message, "awal");
    drop(s);
    let _ = std::fs::remove_file(&path);
}
