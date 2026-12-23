package com.nex.vps

/**
 * Jembatan ke library Rust `libnex_core.so`.
 * Nama fungsi di sini harus sama dengan Java_com_nex_vps_NativeBridge_* di src/jni_bridge.rs.
 */
object NativeBridge {
    private var loaded = false
    private var loadError: String? = null

    init {
        try {
            System.loadLibrary("nex_core")
            loaded = true
        } catch (e: UnsatisfiedLinkError) {
            loadError = e.message
        }
    }

    val isLoaded: Boolean get() = loaded
    val error: String? get() = loadError

    external fun nativeInit(dbPath: String): Boolean
    external fun nativeStart(bind: String): Boolean
    external fun nativeSetTls(enabled: Boolean)
    external fun nativeStop(): Boolean
    external fun nativeStatus(): String
    external fun nativeLogs(): String
}
