use nex_core::auth::{AuthError, AuthStore, DeviceStatus};

const KEY_A: &str = "perangkat-alpha-0001";
const KEY_B: &str = "perangkat-beta-000002";
const LAN_IP: &str = "192.168.1.23";

fn store() -> AuthStore {
    let a = AuthStore::in_memory().unwrap();
    a.setup("rahasia123").unwrap();
    a
}

#[test]
fn new_device_is_pending_until_approved_on_server() {
    let a = store();
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop Rina"),
        Err(AuthError::DevicePending)
    );

    let list = a.list_devices().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].status, "pending");
    assert_eq!(list[0].name, "Laptop Rina");
    assert_eq!(list[0].last_ip, LAN_IP);

    // Setelah disetujui, login dari perangkat yang sama memberi sesi.
    assert!(a.set_device_status(list[0].id, DeviceStatus::Approved).unwrap());
    let token = a
        .login_device("rahasia123", LAN_IP, KEY_A, "Laptop Rina")
        .unwrap();
    assert!(a.validate(&token));
}

#[test]
fn wrong_password_never_registers_a_device() {
    let a = store();
    assert_eq!(
        a.login_device("salah-salah", LAN_IP, KEY_A, "Penyusup"),
        Err(AuthError::WrongPassword)
    );
    assert!(a.list_devices().unwrap().is_empty());
}

#[test]
fn approved_device_with_wrong_password_still_fails() {
    let a = store();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop");
    let id = a.list_devices().unwrap()[0].id;
    a.set_device_status(id, DeviceStatus::Approved).unwrap();

    assert_eq!(
        a.login_device("salah-salah", LAN_IP, KEY_A, "Laptop"),
        Err(AuthError::WrongPassword)
    );
}

#[test]
fn revoking_device_ends_its_sessions_and_blocks_new_logins() {
    let a = store();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop");
    let id = a.list_devices().unwrap()[0].id;
    a.set_device_status(id, DeviceStatus::Approved).unwrap();
    let token = a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop").unwrap();
    assert!(a.validate(&token));

    assert!(a.set_device_status(id, DeviceStatus::Revoked).unwrap());
    assert!(!a.validate(&token));
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop"),
        Err(AuthError::DeviceRevoked)
    );
}

#[test]
fn revoking_a_device_does_not_touch_the_server_device_session() {
    let a = store();
    let local = a.login("rahasia123").unwrap();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_B, "Tablet");
    let id = a.list_devices().unwrap()[0].id;
    a.set_device_status(id, DeviceStatus::Approved).unwrap();
    let remote = a.login_device("rahasia123", LAN_IP, KEY_B, "Tablet").unwrap();

    a.set_device_status(id, DeviceStatus::Revoked).unwrap();
    assert!(!a.validate(&remote));
    assert!(a.validate(&local));
}

#[test]
fn approving_one_device_does_not_approve_another() {
    let a = store();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_A, "Satu");
    let _ = a.login_device("rahasia123", LAN_IP, KEY_B, "Dua");
    let list = a.list_devices().unwrap();
    assert_eq!(list.len(), 2);

    let satu = list.iter().find(|d| d.name == "Satu").unwrap().id;
    a.set_device_status(satu, DeviceStatus::Approved).unwrap();

    assert!(a.login_device("rahasia123", LAN_IP, KEY_A, "Satu").is_ok());
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, KEY_B, "Dua"),
        Err(AuthError::DevicePending)
    );
}

#[test]
fn malformed_device_key_is_rejected_before_anything_is_stored() {
    let a = store();
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, "pendek", "X"),
        Err(AuthError::DeviceInvalid)
    );
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, "kunci dengan spasi!!", "X"),
        Err(AuthError::DeviceInvalid)
    );
    assert!(a.list_devices().unwrap().is_empty());
}

#[test]
fn device_name_is_cleaned_and_truncated() {
    let a = store();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_A, "Tab\tNama");
    let _ = a.login_device("rahasia123", LAN_IP, KEY_B, &"a".repeat(60));

    let names: Vec<String> = a.list_devices().unwrap().into_iter().map(|d| d.name).collect();
    assert!(names.contains(&"TabNama".to_string()));
    assert!(names.iter().any(|n| n.chars().count() == 40));
}

#[test]
fn unknown_device_id_reports_not_found() {
    let a = store();
    assert!(!a.set_device_status(999, DeviceStatus::Approved).unwrap());
    assert!(!a.set_device_status(999, DeviceStatus::Revoked).unwrap());
}

#[test]
fn approval_is_required_by_default() {
    let a = store();
    assert!(a.device_approval_required().unwrap());
}

#[test]
fn turning_approval_off_lets_new_devices_log_in_directly() {
    let a = store();
    a.set_device_approval_required(false).unwrap();
    let token = a
        .login_device("rahasia123", LAN_IP, KEY_A, "Laptop Rina")
        .unwrap();
    assert!(a.validate(&token));
    assert_eq!(a.list_devices().unwrap()[0].status, "approved");
}

#[test]
fn revoked_device_stays_blocked_even_when_approval_is_off() {
    let a = store();
    let _ = a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop");
    let id = a.list_devices().unwrap()[0].id;
    a.set_device_status(id, DeviceStatus::Revoked).unwrap();

    a.set_device_approval_required(false).unwrap();
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, KEY_A, "Laptop"),
        Err(AuthError::DeviceRevoked)
    );
}

#[test]
fn turning_approval_back_on_makes_new_devices_pending_again() {
    let a = store();
    a.set_device_approval_required(false).unwrap();
    a.set_device_approval_required(true).unwrap();
    assert_eq!(
        a.login_device("rahasia123", LAN_IP, KEY_B, "Tablet"),
        Err(AuthError::DevicePending)
    );
}
