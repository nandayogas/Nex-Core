//! Fungsi JNI untuk Kotlin: `com.nex.vps.NativeBridge`.
//! Jika nama package Kotlin berubah, ubah prefix nama fungsi di sini juga.

use jni::{
    objects::{JClass, JString},
    sys::{jboolean, jfloat, jint, jstring, JNI_FALSE, JNI_TRUE},
    JNIEnv,
};

use crate::bridge;

fn to_jstring(env: &mut JNIEnv, s: &str) -> jstring {
    match env.new_string(s) {
        Ok(js) => js.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeStart<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    bind: JString<'local>,
) -> jboolean {
    let bind: String = match env.get_string(&bind) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    match bridge::start(&bind) {
        Ok(()) => JNI_TRUE,
        Err(_) => JNI_FALSE, // detail error ada di nativeStatus() dan nativeLogs()
    }
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeStop<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jboolean {
    match bridge::stop() {
        Ok(()) => JNI_TRUE,
        Err(_) => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeStatus<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    to_jstring(&mut env, &bridge::status_json())
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeLogs<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    to_jstring(&mut env, &bridge::logs_json())
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeInit<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    db_path: JString<'local>,
) -> jboolean {
    let path: String = match env.get_string(&db_path) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    bridge::init(&path);
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeInitStorage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    root: JString<'local>,
) -> jboolean {
    let path: String = match env.get_string(&root) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    bridge::init_storage(&path);
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeSetTls<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    enabled: jboolean,
) {
    bridge::set_tls(enabled != JNI_FALSE);
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeBackupExport<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    dest: JString<'local>,
    password: JString<'local>,
) -> jstring {
    let dest: String = match env.get_string(&dest) {
        Ok(s) => s.into(),
        Err(_) => return to_jstring(&mut env, "lokasi tujuan tidak terbaca"),
    };
    let password: String = match env.get_string(&password) {
        Ok(s) => s.into(),
        Err(_) => return to_jstring(&mut env, "password tidak terbaca"),
    };
    // String kosong berarti berhasil. Selain itu isinya pesan error.
    let msg = match bridge::backup_export(&dest, &password) {
        Ok(()) => String::new(),
        Err(e) => e,
    };
    to_jstring(&mut env, &msg)
}

#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeBackupImport<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    src: JString<'local>,
    password: JString<'local>,
) -> jstring {
    let src: String = match env.get_string(&src) {
        Ok(s) => s.into(),
        Err(_) => return to_jstring(&mut env, "lokasi berkas tidak terbaca"),
    };
    let password: String = match env.get_string(&password) {
        Ok(s) => s.into(),
        Err(_) => return to_jstring(&mut env, "password tidak terbaca"),
    };
    let msg = match bridge::backup_import(&src, &password) {
        Ok(()) => String::new(),
        Err(e) => e,
    };
    to_jstring(&mut env, &msg)
}

/// Baterai dan suhu dari Android. `battery_percent` bernilai -1 jika tidak diketahui,
/// dan `temp_c` bernilai NaN jika tidak diketahui.
#[no_mangle]
pub extern "system" fn Java_com_nex_vps_NativeBridge_nativeSetDevicePower<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    battery_percent: jint,
    charging: jboolean,
    temp_c: jfloat,
) {
    let battery = crate::monitor::android_battery(battery_percent);
    // Status pengisian hanya berarti jika level baterai diketahui.
    let charging = battery.map(|_| charging != JNI_FALSE);
    crate::monitor::set_android_power(battery, charging, crate::monitor::android_temp(temp_c));
}
