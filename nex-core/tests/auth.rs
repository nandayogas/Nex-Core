use nex_core::auth::{AuthError, AuthStore};

#[test]
fn setup_once_then_login_and_logout() {
    let a = AuthStore::in_memory().unwrap();
    assert!(!a.is_setup().unwrap());

    assert_eq!(a.setup("pendek"), Err(AuthError::WeakPassword));
    a.setup("rahasia123").unwrap();
    assert!(a.is_setup().unwrap());
    assert_eq!(a.setup("lainnya123"), Err(AuthError::AlreadySetup));

    let token = a.login("rahasia123").unwrap();
    assert!(a.validate(&token));
    assert!(!a.validate("token-palsu"));

    a.logout(&token).unwrap();
    assert!(!a.validate(&token));
}

#[test]
fn login_before_setup_is_rejected() {
    let a = AuthStore::in_memory().unwrap();
    assert_eq!(a.login("apa-saja"), Err(AuthError::NotSetup));
}

#[test]
fn five_wrong_passwords_lock_login() {
    let a = AuthStore::in_memory().unwrap();
    a.setup("rahasia123").unwrap();

    for _ in 0..5 {
        assert_eq!(a.login("salah-salah"), Err(AuthError::WrongPassword));
    }
    match a.login("rahasia123") {
        Err(AuthError::Locked { .. }) => {}
        other => panic!("harus terkunci, dapat {other:?}"),
    }
}
