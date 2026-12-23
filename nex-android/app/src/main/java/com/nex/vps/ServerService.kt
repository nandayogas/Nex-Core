package com.nex.vps

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import java.io.File

/**
 * Foreground Service: menjaga proses tetap hidup saat aplikasi ditutup,
 * selama server berjalan. Notifikasi persisten menunjukkan server aktif.
 */
class ServerService : Service() {

    override fun onCreate() {
        super.onCreate()
        // Service bisa dijalankan tanpa Activity (misalnya setelah restart), jadi init DB di sini juga.
        if (NativeBridge.isLoaded) {
            NativeBridge.nativeInit(File(filesDir, "nex.db").absolutePath)
        }
        Net.init(this)
        ensureChannel(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> {
                val bind = intent.getStringExtra(EXTRA_BIND) ?: DEFAULT_BIND
                // Harus dipanggil dalam 5 detik setelah startForegroundService.
                if (!goForeground("Menjalankan server di $bind")) {
                    stopSelf()
                    return START_NOT_STICKY
                }
                Thread {
                    val https = Net.wantsHttps(this)
                    if (NativeBridge.isLoaded) NativeBridge.nativeSetTls(https)
                    val ok = NativeBridge.isLoaded && NativeBridge.nativeStart(bind)
                    if (ok) Net.https = https
                    // Jika gagal dan server memang tidak berjalan, lepas notifikasi.
                    if (!ok && !isRunning()) {
                        stopForegroundCompat()
                        stopSelf()
                    }
                }.start()
            }
            ACTION_STOP -> {
                Thread {
                    if (NativeBridge.isLoaded) NativeBridge.nativeStop()
                    stopForegroundCompat()
                    stopSelf()
                }.start()
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun isRunning(): Boolean =
        NativeBridge.isLoaded && NativeBridge.nativeStatus().contains("\"state\":\"RUNNING\"")

    /** Mengembalikan false jika startForeground gagal, dan alasannya disimpan di lastServiceError. */
    private fun goForeground(text: String): Boolean {
        return try {
            val notification = buildNotification(text)
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIF_ID, notification)
            }
            running = true
            lastServiceError = null
            true
        } catch (e: Exception) {
            running = false
            lastServiceError = "startForeground gagal: ${e.javaClass.simpleName}: ${e.message}"
            false
        }
    }

    private fun stopForegroundCompat() {
        running = false
        stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private fun buildNotification(text: String): Notification =
        Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("NEX VPS")
            .setContentText(text)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setOngoing(true)
            // Pop-up hanya saat notifikasi pertama dikirim, bukan setiap update.
            .setOnlyAlertOnce(true)
            .build()

    companion object {
        const val ACTION_START = "com.nex.vps.START"
        const val ACTION_STOP = "com.nex.vps.STOP"
        const val EXTRA_BIND = "bind"
        const val CHANNEL_ID = "nex_server_alert"
        private const val LEGACY_CHANNEL_ID = "nex_server"
        private const val DEFAULT_BIND = "127.0.0.1:8080"
        private const val NOTIF_ID = 1

        /** Diisi oleh service, dibaca panel diagnosis. */
        @Volatile var running: Boolean = false
        @Volatile var lastServiceError: String? = null

        /** Membuat kanal notifikasi, dipanggil juga saat aplikasi dibuka agar terlihat di diagnosis. */
        fun ensureChannel(context: Context) {
            val nm = context.getSystemService(NotificationManager::class.java)
            // Kanal lama dengan importance LOW tidak bisa dinaikkan, jadi dihapus dan dibuat ulang.
            nm.deleteNotificationChannel(LEGACY_CHANNEL_ID)
            val channel = NotificationChannel(
                CHANNEL_ID, "Server NEX VPS", NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Notifikasi saat server NEX VPS berjalan"
            }
            nm.createNotificationChannel(channel)
        }

        fun start(context: Context, bind: String) {
            val intent = Intent(context, ServerService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_BIND, bind)
            context.startForegroundService(intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, ServerService::class.java).setAction(ACTION_STOP)
            context.startService(intent)
        }
    }
}
