package com.nex.vps

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.weight
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

/**
 * Layout Dashboard sesuai mockup. Hanya menampilkan data nyata:
 * - Status dan alamat dari engine (nativeStatus).
 * - RAM, storage, dan jumlah core dari DeviceInfo.
 * Angka yang belum punya sumber data nyata (CPU %, uptime, koneksi aktif)
 * ditampilkan sebagai "—", tidak diisi nilai tiruan.
 */
@Composable
fun DashboardScreen(
    serverState: String,        // STOPPED, STARTING, RUNNING, STOPPING, ERROR
    address: String?,
    lastError: String?,
    device: DeviceInfo?,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onRestart: () -> Unit,
) {
    val running = serverState == "RUNNING"
    val busy = serverState == "STARTING" || serverState == "STOPPING"

    Column(
        modifier = Modifier.fillMaxWidth().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        StatusCard(serverState, address, lastError)
        MetricRow(
            title1 = "RAM",
            value1 = device?.let { "%.1f GB".format(it.availRamGb) } ?: "—",
            sub1 = device?.let { "tersedia dari %.1f GB".format(it.totalRamGb) } ?: "",
            title2 = "Storage",
            value2 = device?.let { "%.1f GB".format(it.storageFreeGb) } ?: "—",
            sub2 = device?.let { "kosong dari %.1f GB".format(it.storageTotalGb) } ?: "",
        )
        MetricRow(
            title1 = "CPU",
            value1 = "—",
            sub1 = device?.let { "${it.cpuCores} core" } ?: "",
            title2 = "Uptime",
            value2 = "—",
            sub2 = "belum tersedia",
        )
        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)
    }
}

@Composable
private fun StatusCard(serverState: String, address: String?, lastError: String?) {
    val badgeColor = when (serverState) {
        "RUNNING" -> NexColors.Online
        "ERROR" -> NexColors.Danger
        else -> NexColors.TextSecondary
    }
    val label = when (serverState) {
        "RUNNING" -> "Server Online"
        "STARTING" -> "Memulai..."
        "STOPPING" -> "Menghentikan..."
        "ERROR" -> "Error"
        else -> "Server Berhenti"
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = NexColors.Surface),
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "●  $label",
                    color = badgeColor,
                    style = MaterialTheme.typography.titleMedium,
                )
            }
            Text(
                text = address?.let { "Alamat: http://$it" } ?: "Belum berjalan",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodyMedium,
            )
            if (lastError != null) {
                Text(
                    text = "Error terakhir: $lastError",
                    color = NexColors.Danger,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

@Composable
private fun MetricRow(
    title1: String, value1: String, sub1: String,
    title2: String, value2: String, sub2: String,
) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
        MetricCard(title1, value1, sub1, Modifier.weight(1f))
        MetricCard(title2, value2, sub2, Modifier.weight(1f))
    }
}

@Composable
private fun MetricCard(title: String, value: String, sub: String, modifier: Modifier) {
    Card(
        modifier = modifier,
        colors = CardDefaults.cardColors(containerColor = NexColors.Surface),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(title, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
            Text(value, color = NexColors.Accent, style = MaterialTheme.typography.titleLarge)
            if (sub.isNotEmpty()) {
                Text(sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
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
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        Button(
            onClick = onStart,
            enabled = !running && !busy,
            modifier = Modifier.weight(1f),
            colors = ButtonDefaults.buttonColors(
                containerColor = NexColors.Online,
                contentColor = NexColors.TextPrimary,
                disabledContainerColor = NexColors.SurfaceRow,
                disabledContentColor = NexColors.TextSecondary,
            ),
        ) { Text("Start") }
        Button(
            onClick = onStop,
            enabled = running && !busy,
            modifier = Modifier.weight(1f),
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
            colors = ButtonDefaults.buttonColors(
                containerColor = NexColors.Primary,
                contentColor = NexColors.TextPrimary,
                disabledContainerColor = NexColors.SurfaceRow,
                disabledContentColor = NexColors.TextSecondary,
            ),
        ) { Text("Restart") }
    }
}
