use nex_core::auth::{AuthError, AuthStore};

#[test]
fn lockout_is_per_client() {
    let a = AuthStore::in_memory().unwrap();
    a.setup("rahasia123").unwrap();

    // Klien A salah 5 kali: A terkunci.
    for _ in 0..5 {
        assert_eq!(a.login_from("salah-salah", "10.0.0.1"), Err(AuthError::WrongPassword));
    }
    assert!(matches!(
        a.login_from("rahasia123", "10.0.0.1"),
        Err(AuthError::Locked { .. })
    ));

    // Klien B tidak ikut terkunci dan tetap bisa login dengan password benar.
    assert!(a.login_from("rahasia123", "10.0.0.2").is_ok());
}

#[test]
fn success_resets_failure_count() {
    let a = AuthStore::in_memory().unwrap();
    a.setup("rahasia123").unwrap();

    for _ in 0..4 {
        assert_eq!(a.login_from("salah-salah", "10.0.0.3"), Err(AuthError::WrongPassword));
    }
    assert!(a.login_from("rahasia123", "10.0.0.3").is_ok());
    // Setelah berhasil, hitungan kembali nol: 4 kegagalan lagi belum mengunci.
    for _ in 0..4 {
        assert_eq!(a.login_from("salah-salah", "10.0.0.3"), Err(AuthError::WrongPassword));
    }
    assert!(a.login_from("rahasia123", "10.0.0.3").is_ok());
}
