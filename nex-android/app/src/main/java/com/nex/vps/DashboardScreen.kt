package com.nex.vps

import androidx.compose.foundation.layout.*
import android.net.TrafficStats
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.delay

/**
 * Layout Dashboard sesuai sketsa. Hanya menampilkan data nyata:
 * - Status dan alamat dari engine.
 * - RAM, storage, dan jumlah core dari DeviceInfo.
 * - Log terbaru dari engine.
 * Nilai yang belum punya sumber data (CPU %, uptime, koneksi aktif) ditampilkan "—".
 */
@Composable
fun DashboardScreen(
    serverState: String,        // STOPPED, STARTING, RUNNING, STOPPING, ERROR
    address: String?,
    lastError: String?,
    device: DeviceInfo?,
    logs: String,
    uptimeSecs: Long?,
    activeClients: Int?,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onRestart: () -> Unit,
) {
    val running = serverState == "RUNNING"
    val busy = serverState == "STARTING" || serverState == "STOPPING"
    val (label, color) = serverStateLabel(serverState)

    Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
        NexCard {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    StatusPill(label, color)
                    Text(
                        address?.let { "http://$it" } ?: "Belum berjalan",
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    lastError?.let {
                        Text(
                            "Error terakhir: $it",
                            color = NexColors.Danger,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
                ServerIllustration(Modifier.size(72.dp))
            }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                "Uptime",
                uptimeSecs?.let { "%02d:%02d:%02d".format(it / 3600, it % 3600 / 60, it % 60) } ?: "—",
                if (uptimeSecs != null) "sejak Start" else "server mati",
                Modifier.weight(1f),
            )
            MetricTile(
                "Koneksi aktif",
                activeClients?.toString() ?: "—",
                if (activeClients != null) "IP, 5 menit terakhir" else "server mati",
                Modifier.weight(1f),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                "CPU",
                "—",
                device?.let { "${it.cpuCores} core" } ?: "belum tersedia",
                Modifier.weight(1f),
            )
            MetricTile(
                "RAM",
                device?.let { "%.1f GB".format(it.availRamGb) } ?: "—",
                device?.let { "tersedia dari %.1f GB".format(it.totalRamGb) } ?: "",
                Modifier.weight(1f),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                "Storage",
                device?.let { "%.1f GB".format(it.storageFreeGb) } ?: "—",
                device?.let { "kosong dari %.1f GB".format(it.storageTotalGb) } ?: "",
                Modifier.weight(1f),
            )
            NetworkTile(Modifier.weight(1f))
        }

        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)

        ActivityCard(logs)
    }
}

/**
 * Kecepatan jaringan perangkat dari TrafficStats, dihitung dari selisih byte tiap 2 detik.
 * Angka ini untuk seluruh perangkat, bukan hanya aplikasi. Jika perangkat tidak mendukung
 * statistik ini (nilai -1), tile tetap menampilkan "belum tersedia".
 */
@Composable
private fun NetworkTile(modifier: Modifier) {
    var downRate by remember { mutableStateOf<Double?>(null) }
    var upRate by remember { mutableStateOf<Double?>(null) }

    LaunchedEffect(Unit) {
        var lastRx = TrafficStats.getTotalRxBytes()
        var lastTx = TrafficStats.getTotalTxBytes()
        var lastTime = System.nanoTime()
        while (true) {
            delay(2000)
            val rx = TrafficStats.getTotalRxBytes()
            val tx = TrafficStats.getTotalTxBytes()
            val now = System.nanoTime()
            val seconds = (now - lastTime) / 1e9
            if (rx < 0 || tx < 0 || lastRx < 0 || lastTx < 0 || seconds <= 0) {
                downRate = null
                upRate = null
            } else {
                downRate = ((rx - lastRx) / seconds).coerceAtLeast(0.0)
                upRate = ((tx - lastTx) / seconds).coerceAtLeast(0.0)
            }
            lastRx = rx
            lastTx = tx
            lastTime = now
        }
    }

    val down = downRate
    val up = upRate
    MetricTile(
        title = "Network",
        value = if (down == null) "—" else "↓ ${formatRate(down)}",
        sub = if (up == null) "belum tersedia" else "↑ ${formatRate(up)} · perangkat",
        modifier = modifier,
    )
}

private fun formatRate(bytesPerSec: Double): String = when {
    bytesPerSec < 1024 -> "%.0f B/s".format(bytesPerSec)
    bytesPerSec < 1024 * 1024 -> "%.1f KB/s".format(bytesPerSec / 1024)
    else -> "%.1f MB/s".format(bytesPerSec / (1024 * 1024))
}

@Composable
private fun MetricTile(title: String, value: String, sub: String, modifier: Modifier) {
    NexCard(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(title, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
        Text(value, color = NexColors.TextPrimary, style = MaterialTheme.typography.headlineSmall)
        if (sub.isNotEmpty()) {
            Text(sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun ControlRow(
    running: Boolean,
    busy: Boolean,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onRestart: () -> Unit,
) {
    val shape = RoundedCornerShape(14.dp)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        Button(
            onClick = onStart,
            enabled = !running && !busy,
            modifier = Modifier.weight(1f),
            shape = shape,
            colors = ButtonDefaults.buttonColors(
                containerColor = NexColors.Online,
                contentColor = NexColors.BackgroundDeep,
                disabledContainerColor = NexColors.SurfaceRow,
                disabledContentColor = NexColors.TextSecondary,
            ),
        ) { Text("Start") }
        Button(
            onClick = onStop,
            enabled = running && !busy,
            modifier = Modifier.weight(1f),
            shape = shape,
            colors = ButtonDefaults.buttonColors(
                containerColor = NexColors.Danger,
                contentColor = NexColors.TextPrimary,
                disabledContainerColor = NexColors.SurfaceRow,
                disabledContentColor = NexColors.TextSecondary,
            ),
        ) { Text("Stop") }
        Button(
            onClick = onRestart,
            enabled = running && !busy,
            modifier = Modifier.weight(1f),
            shape = shape,
            colors = ButtonDefaults.buttonColors(
                containerColor = NexColors.Primary,
                contentColor = NexColors.TextPrimary,
                disabledContainerColor = NexColors.SurfaceRow,
                disabledContentColor = NexColors.TextSecondary,
            ),
        ) { Text("Restart") }
    }
}

@Composable
private fun ActivityCard(logs: String) {
    // Log engine berurutan dari yang lama ke yang baru. Tampilkan 5 terbaru, terbaru di atas.
    val lines = logs.lines().filter { it.isNotBlank() }.takeLast(5).reversed()
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Aktivitas terbaru", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        if (lines.isEmpty()) {
            Text("(belum ada log)", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        } else {
            lines.forEach {
                Text(it, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}
