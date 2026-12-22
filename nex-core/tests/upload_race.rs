use std::fs;

use nex_core::storage::{Storage, StorageError};

#[test]
fn two_uploads_to_same_name_do_not_share_a_file() {
    let root = std::env::temp_dir().join(format!("nex-race-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let storage = Storage::new(&root).unwrap();

    let (target_a, part_a) = storage.upload_target("sama.txt").unwrap();
    let (target_b, part_b) = storage.upload_target("sama.txt").unwrap();
    assert_ne!(part_a, part_b);

    fs::write(&part_a, "AAAA").unwrap();
    fs::write(&part_b, "BB").unwrap();
    storage.commit_upload(&part_a, &target_a).unwrap();
    assert_eq!(
        storage.commit_upload(&part_b, &target_b),
        Err(StorageError::AlreadyExists)
    );
    assert_eq!(fs::read_to_string(&target_a).unwrap(), "AAAA");
    let _ = fs::remove_dir_all(&root);
}
