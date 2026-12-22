use std::{fs, path::PathBuf};

use nex_core::storage::{Storage, StorageError};

fn temp_storage(name: &str) -> (Storage, PathBuf) {
    let root = std::env::temp_dir().join(format!("nex-ops-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let storage = Storage::new(&root).unwrap();
    (storage, root)
}

#[test]
fn delete_file_and_empty_folder() {
    let (st, root) = temp_storage("delete");
    fs::write(root.join("a.txt"), b"a").unwrap();
    fs::create_dir(root.join("kosong")).unwrap();

    assert_eq!(st.delete("a.txt"), Ok(()));
    assert!(!root.join("a.txt").exists());

    assert_eq!(st.delete("kosong"), Ok(()));
    assert!(!root.join("kosong").exists());

    assert_eq!(st.delete("tidak-ada"), Err(StorageError::NotFound));
}

#[test]
fn delete_refuses_non_empty_folder_and_root() {
    let (st, root) = temp_storage("delete-nonempty");
    fs::create_dir(root.join("isi")).unwrap();
    fs::write(root.join("isi/x.txt"), b"x").unwrap();

    assert_eq!(st.delete("isi"), Err(StorageError::NotEmpty));
    assert!(root.join("isi/x.txt").exists());

    assert_eq!(st.delete(""), Err(StorageError::InvalidPath));
    assert_eq!(st.delete("../x"), Err(StorageError::InvalidPath));
}

#[test]
fn rename_and_move_file() {
    let (st, root) = temp_storage("rename");
    fs::write(root.join("lama.txt"), b"isi").unwrap();
    fs::create_dir(root.join("dir")).unwrap();

    assert_eq!(st.rename("lama.txt", "baru.txt"), Ok(()));
    assert_eq!(fs::read(root.join("baru.txt")).unwrap(), b"isi");
    assert!(!root.join("lama.txt").exists());

    assert_eq!(st.rename("baru.txt", "dir/baru.txt"), Ok(()));
    assert!(root.join("dir/baru.txt").exists());
}

#[test]
fn rename_refuses_existing_target_and_bad_paths() {
    let (st, root) = temp_storage("rename-bad");
    fs::write(root.join("a.txt"), b"a").unwrap();
    fs::write(root.join("b.txt"), b"b").unwrap();

    assert_eq!(st.rename("a.txt", "b.txt"), Err(StorageError::AlreadyExists));
    assert_eq!(st.rename("tidak-ada", "c.txt"), Err(StorageError::NotFound));
    assert_eq!(st.rename("a.txt", "../luar.txt"), Err(StorageError::InvalidPath));
    assert_eq!(st.rename("", "x"), Err(StorageError::InvalidPath));
    assert!(root.join("a.txt").exists());
}

#[test]
fn rename_folder_into_itself_is_refused() {
    let (st, root) = temp_storage("rename-self");
    fs::create_dir_all(root.join("induk/anak")).unwrap();

    assert_eq!(
        st.rename("induk", "induk/anak/induk"),
        Err(StorageError::InvalidPath)
    );
    assert!(root.join("induk/anak").exists());
}
