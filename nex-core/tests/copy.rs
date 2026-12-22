use std::fs;

use nex_core::storage::{Storage, StorageError};

#[test]
fn copy_keeps_source_and_never_overwrites() {
    let root = std::env::temp_dir().join(format!("nex-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let s = Storage::new(&root).unwrap();
    fs::write(s.root().join("a.txt"), "isi").unwrap();

    s.copy_file("a.txt", "b.txt").unwrap();
    assert_eq!(fs::read_to_string(s.root().join("a.txt")).unwrap(), "isi");
    assert_eq!(fs::read_to_string(s.root().join("b.txt")).unwrap(), "isi");
    assert_eq!(s.copy_file("a.txt", "b.txt"), Err(StorageError::AlreadyExists));
    assert_eq!(s.copy_file("a.txt", "../c.txt"), Err(StorageError::InvalidPath));
    let _ = fs::remove_dir_all(&root);
}
