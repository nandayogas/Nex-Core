package com.nex.vps

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import android.os.StatFs

/** Profil perangkat sesuai PRD, bagian Target Device. */
enum class DeviceProfile(val label: String, val range: String) {
    MICRO("Micro", "1–2 GB"),
    STANDARD("Standard", "3–4 GB"),
    ADVANCED("Advanced", "6–8 GB"),
    PROFESSIONAL("Professional", "12 GB+")
}

data class DeviceInfo(
    val totalRamGb: Double,
    val availRamGb: Double,
    val cpuCores: Int,
    val abi: String,
    val apiLevel: Int,
    val androidVersion: String,
    val storageFreeGb: Double,
    val storageTotalGb: Double,
    val batteryPercent: Int,
    val charging: Boolean,
    val thermal: String,
    val profile: DeviceProfile,
    val warnings: List<String>
)

object DeviceDetector {
    private const val GB = 1024.0 * 1024.0 * 1024.0

    fun collect(context: Context): DeviceInfo {
        // RAM dari sistem. Android biasanya melaporkan sedikit di bawah nominal
        // (2 GB sering tampil ~1.9 GB), jadi ambang dibuat dengan margin.
        val am = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val mem = ActivityManager.MemoryInfo().also { am.getMemoryInfo(it) }
        val totalRamGb = mem.totalMem / GB
        val availRamGb = mem.availMem / GB
        val profile = classify(totalRamGb)

        val stat = StatFs(context.filesDir.absolutePath)
        val storageFreeGb = stat.availableBytes / GB
        val storageTotalGb = stat.totalBytes / GB

        val battery = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = battery?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = battery?.getIntExtra(BatteryManager.EXTRA_SCALE, -1) ?: -1
        val percent = if (level >= 0 && scale > 0) level * 100 / scale else -1
        val status = battery?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val charging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL

        val thermalCode = thermalCode(context)
        val abi = Build.SUPPORTED_ABIS.firstOrNull() ?: "tidak diketahui"

        val warnings = mutableListOf<String>()
        if (abi != "arm64-v8a") warnings.add("Engine hanya dibuild untuk arm64-v8a, perangkat ini $abi")
        if (storageFreeGb < 1.0) warnings.add("Penyimpanan hampir penuh (sisa ${"%.1f".format(storageFreeGb)} GB)")
        if (thermalCode >= 3) warnings.add("Suhu perangkat tinggi, sebaiknya kurangi beban server")
        if (percent in 0..15 && !charging) warnings.add("Baterai rendah ($percent%)")
        if (profile == DeviceProfile.MICRO) warnings.add("Perangkat terbatas: hanya layanan ringan yang disarankan")

        return DeviceInfo(
            totalRamGb = totalRamGb,
            availRamGb = availRamGb,
            cpuCores = Runtime.getRuntime().availableProcessors(),
            abi = abi,
            apiLevel = Build.VERSION.SDK_INT,
            androidVersion = Build.VERSION.RELEASE,
            storageFreeGb = storageFreeGb,
            storageTotalGb = storageTotalGb,
            batteryPercent = percent,
            charging = charging,
            thermal = thermalLabel(thermalCode),
            profile = profile,
            warnings = warnings
        )
    }

    fun classify(totalRamGb: Double): DeviceProfile = when {
        totalRamGb < 2.5 -> DeviceProfile.MICRO
        totalRamGb < 5.0 -> DeviceProfile.STANDARD
        totalRamGb < 10.0 -> DeviceProfile.ADVANCED
        else -> DeviceProfile.PROFESSIONAL
    }

    /** Kode thermal status Android 10+ (-1 jika tidak didukung). */
    private fun thermalCode(context: Context): Int {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return -1
        val pm = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        return pm.currentThermalStatus
    }

    private fun thermalLabel(code: Int): String = when (code) {
        -1 -> "tidak didukung"
        0 -> "normal"
        1 -> "ringan"
        2 -> "sedang"
        3 -> "tinggi"
        4 -> "kritis"
        5, 6 -> "darurat"
        else -> "tidak diketahui"
    }
}
