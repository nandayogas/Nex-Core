use std::time::Duration;

use nex_core::shares::{ShareStore, SHARE_TTL};

#[test]
fn create_resolve_and_revoke() {
    let s = ShareStore::default();
    let token = s.create("foto/a.jpg", SHARE_TTL).unwrap();

    assert_eq!(s.path_for(&token), Some("foto/a.jpg".to_string()));
    assert_eq!(s.path_for("salah"), None);

    let id = s.list()[0].id;
    assert!(s.revoke(id));
    assert!(!s.revoke(id));
    assert_eq!(s.path_for(&token), None);
}

#[test]
fn expired_link_is_gone() {
    let s = ShareStore::default();
    let token = s.create("a.txt", Duration::from_secs(0)).unwrap();

    assert_eq!(s.path_for(&token), None);
    assert!(s.list().is_empty());
}
