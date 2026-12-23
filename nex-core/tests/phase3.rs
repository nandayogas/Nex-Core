use std::{fs, path::PathBuf, time::Duration};

use nex_core::{
    shares::{ShareStore, SHARE_TTL},
    storage::{Storage, StorageError},
};

/// Folder root unik per tes, supaya tes yang berjalan paralel tidak saling bentrok.
fn fresh_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nex-p3-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn search_finds_nested_names_case_insensitively() {
    let root = fresh_root("search");
    let storage = Storage::new(&root).unwrap();
    fs::create_dir_all(root.join("a/b")).unwrap();
    fs::write(root.join("a/b/Foto-Liburan.JPG"), b"x").unwrap();
    fs::write(root.join("catatan.txt"), b"y").unwrap();

    let hits = storage.search("", "liburan", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "a/b/Foto-Liburan.JPG");
    assert_eq!(hits[0].kind, "file");
    assert_eq!(hits[0].size, 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn search_rejects_empty_query_and_escape() {
    let root = fresh_root("search-bad");
    let storage = Storage::new(&root).unwrap();
    assert_eq!(storage.search("", "   ", 10), Err(StorageError::InvalidPath));
    assert_eq!(storage.search("..", "x", 10), Err(StorageError::InvalidPath));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn search_respects_limit() {
    let root = fresh_root("search-limit");
    let storage = Storage::new(&root).unwrap();
    for i in 0..5 {
        fs::write(root.join(format!("file{i}.txt")), b"z").unwrap();
    }
    assert_eq!(storage.search("", "file", 2).unwrap().len(), 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn analytics_sorts_by_size_and_counts_folders_recursively() {
    let root = fresh_root("analytics");
    let storage = Storage::new(&root).unwrap();
    fs::create_dir_all(root.join("big/deep")).unwrap();
    fs::write(root.join("big/deep/a.bin"), vec![0u8; 100]).unwrap();
    fs::create_dir_all(root.join("small")).unwrap();
    fs::write(root.join("small/b.bin"), vec![0u8; 10]).unwrap();
    fs::write(root.join("single.txt"), vec![0u8; 50]).unwrap();

    let items = storage.analytics("").unwrap();
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["big", "single.txt", "small"]);
    assert_eq!(items[0].bytes, 100);
    assert_eq!(items[0].kind, "dir");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn move_across_folders_uses_rename_and_refuses_overwrite() {
    let root = fresh_root("move");
    let storage = Storage::new(&root).unwrap();
    fs::create_dir_all(root.join("a")).unwrap();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::write(root.join("a/x.txt"), b"1").unwrap();

    storage.rename("a/x.txt", "b/x.txt").unwrap();
    assert!(root.join("b/x.txt").exists());
    assert!(!root.join("a/x.txt").exists());

    fs::write(root.join("a/y.txt"), b"2").unwrap();
    fs::write(root.join("b/y.txt"), b"3").unwrap();
    assert_eq!(
        storage.rename("a/y.txt", "b/y.txt"),
        Err(StorageError::AlreadyExists)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn share_survives_reopen_and_stores_only_hash() {
    let db = std::env::temp_dir().join(format!("nex-p3-share-{}.db", std::process::id()));
    let _ = fs::remove_file(&db);
    let token = {
        let s = ShareStore::open(&db).unwrap();
        s.create("foto/a.jpg", SHARE_TTL).unwrap()
    };
    let s = ShareStore::open(&db).unwrap();
    assert_eq!(s.path_for(&token), Some("foto/a.jpg".to_string()));
    assert_eq!(s.path_for("salah"), None);
    drop(s);

    // Token asli tidak boleh ada di file database.
    let raw = fs::read(&db).unwrap();
    assert!(!raw.windows(token.len()).any(|w| w == token.as_bytes()));
    let _ = fs::remove_file(&db);
}

#[test]
fn expired_share_is_removed_on_reopen() {
    let db = std::env::temp_dir().join(format!("nex-p3-expire-{}.db", std::process::id()));
    let _ = fs::remove_file(&db);
    {
        let s = ShareStore::open(&db).unwrap();
        s.create("a.txt", Duration::from_secs(0)).unwrap();
    }
    let s = ShareStore::open(&db).unwrap();
    assert!(s.list().is_empty());
    drop(s);
    let _ = fs::remove_file(&db);
}

#[test]
fn analytics_total_includes_entries_cut_by_limit() {
    use nex_core::storage::ANALYTICS_MAX_ENTRIES;

    let root = fresh_root("analytics-cap");
    let storage = Storage::new(&root).unwrap();
    let count = ANALYTICS_MAX_ENTRIES + 3;
    for i in 0..count {
        fs::write(root.join(format!("f{i:04}.bin")), vec![0u8; 1]).unwrap();
    }

    let report = storage.analytics_report("").unwrap();
    assert_eq!(report.items.len(), ANALYTICS_MAX_ENTRIES);
    assert!(report.truncated);
    assert_eq!(report.total_bytes, count as u64);
    let _ = fs::remove_dir_all(&root);
}
