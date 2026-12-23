use std::{fs, path::PathBuf};

use nex_core::backup::{export, import};

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("nex-backup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn make_source(tag: &str) -> PathBuf {
    let src = temp(tag);
    let db = rusqlite::Connection::open(src.join("nex.db")).unwrap();
    db.execute_batch("CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('halo');")
        .unwrap();
    drop(db);
    fs::create_dir_all(src.join("storage/docs")).unwrap();
    fs::write(src.join("storage/docs/a.txt"), b"isi").unwrap();
    fs::create_dir_all(src.join("storage/sites/blog")).unwrap();
    fs::write(src.join("storage/sites/blog/index.html"), b"<h1>hi</h1>").unwrap();
    fs::create_dir_all(src.join("tls")).unwrap();
    fs::write(src.join("tls/cert.pem"), b"cert").unwrap();
    src
}

#[test]
fn export_then_import_restores_db_and_files() {
    let src = make_source("roundtrip-src");
    let archive = temp("archive").join("backup.zip");
    export(&src, &archive, "rahasia-backup").unwrap();

    let dst = temp("dst");
    import(&archive, &dst, "rahasia-backup").unwrap();

    assert_eq!(fs::read(dst.join("storage/docs/a.txt")).unwrap(), b"isi");
    assert_eq!(
        fs::read(dst.join("storage/sites/blog/index.html")).unwrap(),
        b"<h1>hi</h1>"
    );
    assert_eq!(fs::read(dst.join("tls/cert.pem")).unwrap(), b"cert");
    let conn = rusqlite::Connection::open(dst.join("nex.db")).unwrap();
    let v: String = conn.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
    assert_eq!(v, "halo");
}

#[test]
fn wrong_password_is_rejected_and_nothing_is_restored() {
    let src = make_source("pw-src");
    let archive = temp("archive-pw").join("backup.zip");
    export(&src, &archive, "benar").unwrap();

    let dst = temp("dst-pw");
    assert!(import(&archive, &dst, "salah").is_err());
    assert!(!dst.join("nex.db").exists());
}

#[test]
fn import_replaces_existing_data_and_drops_stale_wal() {
    let src = make_source("replace-src");
    let archive = temp("archive-replace").join("backup.zip");
    export(&src, &archive, "pw-1234").unwrap();

    let dst = temp("dst-replace");
    fs::write(dst.join("nex.db-wal"), b"stale").unwrap();
    fs::create_dir_all(dst.join("storage")).unwrap();
    fs::write(dst.join("storage/lama.txt"), b"hapus").unwrap();

    import(&archive, &dst, "pw-1234").unwrap();
    assert!(!dst.join("nex.db-wal").exists());
    assert!(!dst.join("storage/lama.txt").exists());
    assert!(dst.join("storage/docs/a.txt").exists());
}
