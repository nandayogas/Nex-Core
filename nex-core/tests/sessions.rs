use nex_core::auth::AuthStore;

#[test]
fn list_and_revoke_sessions() {
    let auth = AuthStore::in_memory().unwrap();
    auth.setup("rahasia123").unwrap();
    let mine = auth.login("rahasia123").unwrap();
    let other = auth.login("rahasia123").unwrap();

    let list = auth.list_sessions(&mine).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().filter(|s| s.current).count(), 1);

    assert_eq!(auth.revoke_session("bukan-id").unwrap(), false);
    assert_eq!(auth.revoke_other_sessions(&mine).unwrap(), 1);
    assert!(auth.validate(&mine));
    assert!(!auth.validate(&other));

    let id = auth.list_sessions(&mine).unwrap()[0].id.clone();
    assert!(auth.revoke_session(&id).unwrap());
    assert!(!auth.validate(&mine));
}
