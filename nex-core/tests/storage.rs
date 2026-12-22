use std::{fs, path::PathBuf};

use nex_core::storage::{Storage, StorageError};

fn temp_root(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("nex-storage-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

#[test]
fn lists_folders_first_then_files() {
    let root = temp_root("list");
    let s = Storage::new(&root).unwrap();
    fs::create_dir_all(s.root().join("foto")).unwrap();
    fs::write(s.root().join("catatan.txt"), b"halo").unwrap();

    let items = s.list("").unwrap();
    assert_eq!(items[0].name, "foto");
    assert_eq!(items[0].kind, "dir");
    assert_eq!(items[1].name, "catatan.txt");
    assert_eq!(items[1].size, 4);

    assert_eq!(s.usage_bytes().unwrap(), 4);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_paths_outside_root() {
    let root = temp_root("escape");
    let s = Storage::new(&root).unwrap();
    assert_eq!(s.resolve("../rahasia"), Err(StorageError::InvalidPath));
    assert_eq!(s.resolve("/etc"), Err(StorageError::InvalidPath));
    assert_eq!(s.resolve("a\0b"), Err(StorageError::InvalidPath));
    assert_eq!(s.list("tidak-ada"), Err(StorageError::NotFound));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn rejects_symlink_pointing_outside_root() {
    let root = temp_root("symlink");
    let outside = temp_root("outside");
    fs::create_dir_all(&outside).unwrap();
    let s = Storage::new(&root).unwrap();
    std::os::unix::fs::symlink(&outside, s.root().join("link")).unwrap();

    assert_eq!(s.resolve("link"), Err(StorageError::InvalidPath));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}
