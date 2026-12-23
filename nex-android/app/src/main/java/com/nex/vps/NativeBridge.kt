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
    /** Mengembalikan "" jika berhasil, atau pesan error. */
    external fun nativeBackupExport(dest: String, password: String): String
    /** Mengembalikan "" jika berhasil, atau pesan error. Ditolak jika server masih berjalan. */
    external fun nativeBackupImport(src: String, password: String): String
    /**
     * Baterai (-1 jika tidak diketahui), status pengisian, dan suhu dalam derajat Celsius
     * (NaN jika tidak diketahui). Nilai ini dipakai engine jika sysfs tidak bisa dibaca.
     */
    external fun nativeSetDevicePower(batteryPercent: Int, charging: Boolean, tempC: Float)

    /** Aman dipanggil meski library belum dimuat. */
    fun setDevicePower(batteryPercent: Int, charging: Boolean, tempC: Float) {
        if (loaded) nativeSetDevicePower(batteryPercent, charging, tempC)
    }
}
