package com.nex.vps

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext

data class Diagnostics(
    val appVersion: String,
    val notifPermission: Boolean,
    val notifEnabled: Boolean,
    val channelState: String,
    val serviceRunning: Boolean,
    val serviceError: String?,
    val ignoringBattery: Boolean
)

object DiagnosticsCollector {
    fun collect(context: Context): Diagnostics {
        val version = try {
            context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "?"
        } catch (e: Exception) {
            "?"
        }
        val permGranted = Build.VERSION.SDK_INT < 33 ||
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

        val nm = context.getSystemService(NotificationManager::class.java)
        val channel = nm.getNotificationChannel(ServerService.CHANNEL_ID)
        val channelState = when {
            channel == null -> "belum dibuat (service belum pernah jalan)"
            channel.importance == NotificationManager.IMPORTANCE_NONE -> "dimatikan di pengaturan"
            else -> "aktif"
        }

        val pm = context.getSystemService(Context.POWER_SERVICE) as PowerManager

        return Diagnostics(
            appVersion = version,
            notifPermission = permGranted,
            notifEnabled = nm.areNotificationsEnabled(),
            channelState = channelState,
            serviceRunning = ServerService.running,
            serviceError = ServerService.lastServiceError,
            ignoringBattery = pm.isIgnoringBatteryOptimizations(context.packageName)
        )
    }
}

private fun yesNo(b: Boolean) = if (b) "ya" else "tidak"

@Composable
fun DiagnosticsSection(diag: Diagnostics?) {
    val context = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(6.dpCompat())) {
        Text("Diagnosis", style = MaterialTheme.typography.titleMedium)
        if (diag == null) {
            Text("Membaca diagnosis...", style = MaterialTheme.typography.bodyMedium)
            return@Column
        }
        Text("Versi aplikasi: ${diag.appVersion}", style = MaterialTheme.typography.bodyMedium)
        Text("Izin notifikasi: ${yesNo(diag.notifPermission)}", style = MaterialTheme.typography.bodyMedium)
        Text("Notifikasi diaktifkan sistem: ${yesNo(diag.notifEnabled)}", style = MaterialTheme.typography.bodyMedium)
        Text("Kanal notifikasi: ${diag.channelState}", style = MaterialTheme.typography.bodyMedium)
        Text("Service foreground aktif: ${yesNo(diag.serviceRunning)}", style = MaterialTheme.typography.bodyMedium)
        Text("Tanpa batasan baterai: ${yesNo(diag.ignoringBattery)}", style = MaterialTheme.typography.bodyMedium)
        diag.serviceError?.let {
            Text("Error service: $it", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
        }

        if (!diag.notifPermission && Build.VERSION.SDK_INT >= 33) {
            Button(onClick = {
                (context as? Activity)?.requestPermissions(
                    arrayOf(Manifest.permission.POST_NOTIFICATIONS), 100
                )
            }) { Text("Minta izin notifikasi") }
        }
        Button(onClick = {
            context.startActivity(
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            )
        }) { Text("Buka pengaturan notifikasi") }
        Button(onClick = {
            context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }) { Text("Buka pengaturan baterai") }
    }
}

private fun Int.dpCompat() = androidx.compose.ui.unit.Dp(this.toFloat())
