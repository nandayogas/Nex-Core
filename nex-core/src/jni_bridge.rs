//! Fungsi JNI untuk Kotlin: `com.nex.vps.NativeBridge`.
//! Jika nama package Kotlin berubah, ubah prefix nama fungsi di sini juga.

use jni::{
    objects::{JClass, JString},
    sys::{jboolean, jstring, JNI_FALSE, JNI_TRUE},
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
