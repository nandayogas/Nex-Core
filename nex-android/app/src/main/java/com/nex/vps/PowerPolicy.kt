package com.nex.vps

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay

/**
 * Pengatur hemat daya. Menentukan seberapa sering aplikasi memperbarui data.
 *
 * - Aplikasi di latar belakang: pembaruan 10 kali lebih jarang.
 * - Mode hemat aktif (baterai <= 20% dan tidak dicas, atau suhu >= 42 C, atau thermal status berat): 4 kali lebih jarang.
 *
 * Pembaruan tidak dihentikan total. Dengan begitu status server tetap benar saat aplikasi dibuka lagi.
 * Server sendiri tidak terpengaruh, karena berjalan di foreground service.
 */
object PowerPolicy {
    private const val LOW_BATTERY = 20
    private const val HOT_CELSIUS = 42f
    private const val THERMAL_SEVERE = 3 // PowerManager.THERMAL_STATUS_SEVERE

    var foreground by mutableStateOf(true)
    var batteryPercent by mutableStateOf(-1)
    var charging by mutableStateOf(false)
    var tempCelsius by mutableStateOf<Float?>(null)
    var thermalStatus by mutableStateOf(0)

    val saverActive: Boolean
        get() = (!charging && batteryPercent in 0..LOW_BATTERY) ||
            (tempCelsius ?: 0f) >= HOT_CELSIUS ||
            thermalStatus >= THERMAL_SEVERE

    fun intervalMs(baseMs: Long): Long = when {
        !foreground -> baseMs * 10
        saverActive -> baseMs * 4
        else -> baseMs
    }

    /** Menunggu sesuai kebijakan daya untuk interval dasar [baseMs]. Pengganti delay() di setiap loop polling. */
    suspend fun pace(baseMs: Long) {
        delay(intervalMs(baseMs))
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private var receiver: BroadcastReceiver? = null
    private var thermalListener: Any? = null

    /** Panggil sekali dari onCreate. Membaca baterai saat ini, lalu memantau perubahannya. */
    fun start(context: Context) {
        val app = context.applicationContext
        readBattery(app.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)))
        if (receiver == null) {
            receiver = object : BroadcastReceiver() {
                override fun onReceive(c: Context?, intent: Intent?) = readBattery(intent)
            }
            app.registerReceiver(receiver, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        }
        if (Build.VERSION.SDK_INT >= 29 && thermalListener == null) {
            val pm = app.getSystemService(PowerManager::class.java)
            val listener = PowerManager.OnThermalStatusChangedListener { status ->
                mainHandler.post { thermalStatus = status }
            }
            pm.addThermalStatusListener(listener)
            thermalListener = listener
        }
    }

    /** Panggil dari onDestroy untuk melepas pemantauan. */
    fun stop(context: Context) {
        val app = context.applicationContext
        receiver?.let { runCatching { app.unregisterReceiver(it) } }
        receiver = null
        if (Build.VERSION.SDK_INT >= 29) {
            val listener = thermalListener as? PowerManager.OnThermalStatusChangedListener
            if (listener != null) {
                app.getSystemService(PowerManager::class.java).removeThermalStatusListener(listener)
            }
        }
        thermalListener = null
    }

    private fun readBattery(intent: Intent?) {
        if (intent == null) return
        val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
        batteryPercent = if (level >= 0 && scale > 0) level * 100 / scale else -1
        val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
        charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
        val tenths = intent.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, Int.MIN_VALUE)
        tempCelsius = if (tenths == Int.MIN_VALUE) null else tenths / 10f
        // Kirim ke engine hanya jika level baterai diketahui. Suhu tanpa data dikirim sebagai NaN.
        if (batteryPercent >= 0) {
            NativeBridge.setDevicePower(batteryPercent, charging, tempCelsius ?: Float.NaN)
        }
    }
}
