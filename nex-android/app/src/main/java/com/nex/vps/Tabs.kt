package com.nex.vps

import androidx.compose.foundation.layout.*
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import android.content.Context
import android.net.TrafficStats
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import com.nex.vps.ui.theme.NexColors
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.delay

/** Tab Cloud: pemakaian penyimpanan perangkat (nyata) dan pintu masuk Private Cloud. */
@Composable
fun CloudTab(device: DeviceInfo?, onOpenFiles: () -> Unit) {
    val total = device?.storageTotalGb ?: 0.0
    val free = device?.storageFreeGb ?: 0.0
    val used = (total - free).coerceAtLeast(0.0)
    val percent: Float? = if (device != null && total > 0.0) (used / total).toFloat() else null

    NexCard {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            UsageRing(
                percent = percent,
                centerText = percent?.let { "%.0f%%".format(it * 100) } ?: "—",
                modifier = Modifier.size(120.dp),
            )
            Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
                Text(
                    if (device != null) "%.1f GB / %.1f GB".format(used, total) else "—",
                    color = NexColors.TextPrimary,
                    style = MaterialTheme.typography.titleMedium,
                )
                Text(
                    "Terpakai di penyimpanan perangkat",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Private Cloud", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            "Upload, unduh, dan kelola file di penyimpanan pribadi Anda.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
        Button(
            onClick = onOpenFiles,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = NexColors.Primary),
        ) { Text("Buka File Manager") }
    }
}

/** Tab Tools: daftar alat yang sudah tersedia. */
@Composable
fun ToolsTab(onWebHosting: () -> Unit, onAppManager: () -> Unit, onDevTools: () -> Unit) {
    ToolItem("Web Hosting", "Hosting situs statis dari folder sites/", onWebHosting)
    ToolItem("App Manager", "Layanan server: aktifkan atau matikan", onAppManager)
    ToolItem("Developer Tools", "Uji endpoint API dan lihat request", onDevTools)
}

@Composable
private fun ToolItem(title: String, subtitle: String, onClick: () -> Unit) {
    NexCard(verticalArrangement = Arrangement.spacedBy(4.dp), onClick = onClick) {
        Text(title, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(subtitle, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

/** Tab Network: akses LAN (sudah berfungsi) dan tempat untuk fitur fase berikutnya. */
@Composable
fun NetworkTab(
    lan: Boolean,
    lanAddress: String?,
    onLanChange: (Boolean) -> Unit,
    message: String,
    port: String,
    onPortChange: (String) -> Unit,
) {
    IpAddressCard()
    TrafficTodayCard()
    NexCard {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Akses dari LAN (Wi-Fi)", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(
                    "Perangkat lain di Wi-Fi yang sama bisa membuka dashboard.",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Switch(checked = lan, onCheckedChange = onLanChange)
        }
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        OutlinedTextField(
            value = port,
            onValueChange = onPortChange,
            label = { Text("Port server") },
            singleLine = true,
            isError = port.toIntOrNull()?.let { it !in 1024..65535 } ?: true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier.fillMaxWidth(),
        )
        Text(
            "1024 sampai 65535. Berlaku setelah server di-Stop lalu Start lagi.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }

    if (lan && lanAddress != null) {
        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Alamat LAN", color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
            Text(lanAddress, color = NexColors.Accent, style = MaterialTheme.typography.titleMedium)
            Text(
                "Hanya untuk Wi-Fi rumah. Koneksi belum terenkripsi (HTTP). Berlaku saat Start berikutnya.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }

    if (message.isNotEmpty()) {
        Text(message, color = NexColors.Danger, style = MaterialTheme.typography.bodyMedium)
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Remote access", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            "Belum tersedia. Akan hadir di fase Network & Security.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

/** Tab Settings: info perangkat, diagnosis, log lengkap, dan fitur yang belum tersedia. */
@Composable
fun SettingsTab(device: DeviceInfo?, diag: Diagnostics?, logs: String) {
    NexCard { DeviceSection(device) }
    NexCard { DiagnosticsSection(diag) }
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Log server", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            logs.ifEmpty { "(belum ada log)" },
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Segera hadir", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            "Profil admin, backup dan restore, serta pengaturan tampilan.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

private const val TRAFFIC_PREFS = "nex_traffic"

/** IP address Wi-Fi perangkat, diperbarui tiap 5 detik. Null berarti Wi-Fi belum terhubung. */
@Composable
private fun IpAddressCard() {
    var ip by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            ip = LanAddress.wifiIpv4()
            delay(5000)
        }
    }
    NexCard(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text("IP address Wi-Fi", color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
        Text(
            ip ?: "Wi-Fi belum terhubung",
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            "Server LAN hanya terbuka di alamat ini, bukan di jaringan seluler.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

/**
 * Traffic hari ini dari TrafficStats. TrafficStats menghitung sejak perangkat hidup, jadi
 * aplikasi menyimpan titik awal per hari. Angkanya dihitung sejak aplikasi pertama kali
 * membaca data hari itu. Kalau perangkat restart, titik awal diatur ulang.
 */
@Composable
private fun TrafficTodayCard() {
    val context = LocalContext.current
    var downToday by remember { mutableStateOf<Long?>(null) }
    var upToday by remember { mutableStateOf<Long?>(null) }

    LaunchedEffect(Unit) {
        val prefs = context.getSharedPreferences(TRAFFIC_PREFS, Context.MODE_PRIVATE)
        while (true) {
            val rx = TrafficStats.getTotalRxBytes()
            val tx = TrafficStats.getTotalTxBytes()
            if (rx < 0 || tx < 0) {
                downToday = null
                upToday = null
            } else {
                val today = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
                val savedDay = prefs.getString("day", null)
                val baseRx = prefs.getLong("rx", rx)
                val baseTx = prefs.getLong("tx", tx)
                if (savedDay != today || rx < baseRx || tx < baseTx) {
                    prefs.edit().putString("day", today).putLong("rx", rx).putLong("tx", tx).apply()
                    downToday = 0L
                    upToday = 0L
                } else {
                    downToday = rx - baseRx
                    upToday = tx - baseTx
                }
            }
            delay(5000)
        }
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Traffic hari ini", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            "↓ ${downToday?.let { formatTraffic(it) } ?: "—"}    ↑ ${upToday?.let { formatTraffic(it) } ?: "—"}",
            color = NexColors.Accent,
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            "Seluruh perangkat, dihitung sejak aplikasi membaca data hari ini.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

private fun formatTraffic(b: Long): String = when {
    b < 1024 -> "$b B"
    b < 1024L * 1024 -> "%.1f KB".format(b / 1024.0)
    b < 1024L * 1024 * 1024 -> "%.1f MB".format(b / (1024.0 * 1024))
    else -> "%.2f GB".format(b / (1024.0 * 1024 * 1024))
}
