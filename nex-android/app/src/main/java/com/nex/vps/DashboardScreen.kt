package com.nex.vps

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

/**
 * Layout Dashboard sesuai sketsa. Hanya menampilkan data nyata:
 * - Status dan alamat dari engine.
 * - RAM, storage, dan jumlah core dari DeviceInfo.
 * - Log terbaru dari engine.
 * Nilai yang belum punya sumber data (CPU %, uptime, koneksi, network) ditampilkan "—".
 */
@Composable
fun DashboardScreen(
    serverState: String,        // STOPPED, STARTING, RUNNING, STOPPING, ERROR
    address: String?,
    lastError: String?,
    device: DeviceInfo?,
    logs: String,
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
            MetricTile("Uptime", "—", "belum tersedia", Modifier.weight(1f))
            MetricTile("Koneksi aktif", "—", "belum tersedia", Modifier.weight(1f))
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
            MetricTile("Network", "—", "belum tersedia", Modifier.weight(1f))
        }

        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)

        ActivityCard(logs)
    }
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
