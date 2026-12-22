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

#[test]
fn creates_folder_once_and_needs_parent() {
    let root = temp_root("mkdir");
    let s = Storage::new(&root).unwrap();
    assert_eq!(s.create_dir("foto"), Ok(()));
    assert_eq!(s.create_dir("foto"), Err(StorageError::AlreadyExists));
    assert_eq!(s.create_dir("tidak-ada/anak"), Err(StorageError::NotFound));
    assert_eq!(s.create_dir(""), Err(StorageError::InvalidPath));
    assert_eq!(s.create_dir("pakai.nex-part"), Err(StorageError::InvalidPath));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn upload_writes_to_part_then_commits() {
    let root = temp_root("upload");
    let s = Storage::new(&root).unwrap();
    fs::create_dir_all(s.root().join("docs")).unwrap();

    let (target, part) = s.upload_target("docs/a.txt").unwrap();
    fs::write(&part, b"data").unwrap();
    assert!(!target.exists());
    s.commit_upload(&part, &target).unwrap();

    assert!(!part.exists());
    assert_eq!(fs::read(&target).unwrap(), b"data");
    let names: Vec<String> = s.list("docs").unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, vec!["a.txt".to_string()]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn upload_rejects_existing_reserved_and_escaping_targets() {
    let root = temp_root("upload-reject");
    let s = Storage::new(&root).unwrap();
    fs::write(s.root().join("ada.txt"), b"x").unwrap();
    assert_eq!(s.upload_target("ada.txt"), Err(StorageError::AlreadyExists));
    assert_eq!(s.upload_target("pakai.nex-part"), Err(StorageError::InvalidPath));
    assert_eq!(s.upload_target(""), Err(StorageError::InvalidPath));
    assert_eq!(s.upload_target("../luar.txt"), Err(StorageError::InvalidPath));
    assert_eq!(s.upload_target("tidak-ada/a.txt"), Err(StorageError::NotFound));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn list_hides_upload_parts() {
    let root = temp_root("hide-part");
    let s = Storage::new(&root).unwrap();
    fs::write(s.root().join("a.txt.nex-part"), b"x").unwrap();
    assert!(s.list("").unwrap().is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn file_path_distinguishes_missing_and_folder() {
    let root = temp_root("filepath");
    let s = Storage::new(&root).unwrap();
    fs::create_dir_all(s.root().join("foto")).unwrap();
    fs::write(s.root().join("catatan.txt"), b"halo").unwrap();
    assert!(s.file_path("catatan.txt").is_ok());
    assert_eq!(s.file_path("foto"), Err(StorageError::IsDirectory));
    assert_eq!(s.file_path("hilang.txt"), Err(StorageError::NotFound));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn upload_and_mkdir_reject_parent_symlink_outside_root() {
    let root = temp_root("upload-link");
    let outside = temp_root("upload-link-outside");
    fs::create_dir_all(&outside).unwrap();
    let s = Storage::new(&root).unwrap();
    std::os::unix::fs::symlink(&outside, s.root().join("link")).unwrap();

    assert_eq!(s.upload_target("link/x.txt"), Err(StorageError::InvalidPath));
    assert_eq!(s.create_dir("link/baru"), Err(StorageError::InvalidPath));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}
