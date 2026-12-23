package com.nex.vps

import android.net.TrafficStats
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.delay

private const val NET_HISTORY = 30

/**
 * Layout Dashboard mengikuti sketsa: hero status, uptime dan koneksi, grid metrik 2x2 dengan grafik,
 * tombol Start/Stop/Restart, lalu aktivitas terbaru. Hanya menampilkan data nyata:
 * - Status, alamat, uptime, dan koneksi aktif dari engine.
 * - CPU, RAM, baterai, dan suhu dari engine (/api/status, kolom resources dan power).
 * - Storage dan jumlah core dari DeviceInfo. Riwayat RAM dikumpulkan dari sampel aplikasi.
 * - Kecepatan jaringan dari TrafficStats.
 * Data yang belum bisa dibaca ditampilkan "—", tidak diisi angka tiruan.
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
    ramHistory: List<Double> = emptyList(),
    cpuPercent: Float? = null,
    ramTotalMb: Long? = null,
    ramAvailableMb: Long? = null,
    batteryPercent: Int? = null,
    charging: Boolean? = null,
    tempC: Float? = null,
    serverMode: String? = null,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onRestart: () -> Unit,
) {
    val running = serverState == "RUNNING"
    val busy = serverState == "STARTING" || serverState == "STOPPING"
    val (label, color) = serverStateLabel(serverState)

    Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
        if (PowerPolicy.saverActive) SaverBanner()
        NexCard(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                ServerIllustration(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(150.dp),
                    active = running,
                )
                StatusPill(label, color)
                Text(
                    address?.let { Net.url(it) } ?: "Belum berjalan",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                )
                serverMode?.let { ModeLine(it) }
                lastError?.let {
                    Text(
                        "Error terakhir: $it",
                        color = NexColors.Danger,
                        style = MaterialTheme.typography.bodySmall,
                        textAlign = TextAlign.Center,
                    )
                }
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
                cpuPercent?.let { "%.0f%%".format(it) } ?: "—",
                (device?.let { "${it.cpuCores} core" } ?: "belum tersedia") +
                    (tempC?.let { " · %.0f°C".format(it) } ?: ""),
                Modifier.weight(1f),
            )
            // RAM dari /proc lebih akurat. Jika belum tersedia, pakai data DeviceInfo.
            val usedRamGb: Double? = when {
                ramTotalMb != null && ramAvailableMb != null -> (ramTotalMb - ramAvailableMb) / 1024.0
                else -> device?.let { it.totalRamGb - it.availRamGb }
            }
            val totalRamGb: Double? = ramTotalMb?.let { it / 1024.0 } ?: device?.totalRamGb
            MetricTile(
                "RAM",
                usedRamGb?.let { "%.1f GB".format(it) } ?: "—",
                totalRamGb?.let { "dari %.1f GB".format(it) } ?: "",
                Modifier.weight(1f),
                spark = ramHistory,
                sparkMax = 1.0,
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            val usedStorage = device?.let { it.storageTotalGb - it.storageFreeGb }
            MetricTile(
                "Storage",
                usedStorage?.let { "%.1f GB".format(it) } ?: "—",
                device?.let { "dari %.1f GB".format(it.storageTotalGb) } ?: "",
                Modifier.weight(1f),
            )
            NetworkTile(Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                "Baterai",
                batteryPercent?.let { "$it%" } ?: "—",
                when (charging) {
                    true -> "sedang dicas"
                    false -> "tidak dicas"
                    null -> "belum tersedia"
                },
                Modifier.weight(1f),
            )
            MetricTile(
                "Suhu",
                tempC?.let { "%.1f°C".format(it) } ?: "—",
                if (tempC != null) "sensor perangkat" else "belum tersedia",
                Modifier.weight(1f),
            )
        }

        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)

        ActivityCard(logs)
    }
}

/**
 * Kecepatan jaringan perangkat dari TrafficStats, dihitung dari selisih byte tiap 2 detik.
 * Angka ini untuk seluruh perangkat, bukan hanya aplikasi. Grafik menyimpan 30 sampel terakhir.
 * Jika perangkat tidak mendukung statistik ini (nilai -1), tile tetap menampilkan "—".
 */
@Composable
private fun NetworkTile(modifier: Modifier) {
    var downRate by remember { mutableStateOf<Double?>(null) }
    var upRate by remember { mutableStateOf<Double?>(null) }
    val history = remember { mutableStateListOf<Double>() }

    LaunchedEffect(Unit) {
        var lastRx = TrafficStats.getTotalRxBytes()
        var lastTx = TrafficStats.getTotalTxBytes()
        var lastTime = System.nanoTime()
        while (true) {
            PowerPolicy.pace(2000)
            val rx = TrafficStats.getTotalRxBytes()
            val tx = TrafficStats.getTotalTxBytes()
            val now = System.nanoTime()
            val seconds = (now - lastTime) / 1e9
            if (rx < 0 || tx < 0 || lastRx < 0 || lastTx < 0 || seconds <= 0) {
                downRate = null
                upRate = null
            } else {
                val down = ((rx - lastRx) / seconds).coerceAtLeast(0.0)
                downRate = down
                upRate = ((tx - lastTx) / seconds).coerceAtLeast(0.0)
                history.add(down)
                if (history.size > NET_HISTORY) history.removeAt(0)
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
        spark = history.toList(),
    )
}

private fun formatRate(bytesPerSec: Double): String = when {
    bytesPerSec < 1024 -> "%.0f B/s".format(bytesPerSec)
    bytesPerSec < 1024 * 1024 -> "%.1f KB/s".format(bytesPerSec / 1024)
    else -> "%.1f MB/s".format(bytesPerSec / (1024 * 1024))
}

@Composable
private fun MetricTile(
    title: String,
    value: String,
    sub: String,
    modifier: Modifier,
    spark: List<Double> = emptyList(),
    sparkMax: Double? = null,
) {
    NexCard(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(title, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
        Text(value, color = NexColors.TextPrimary, style = MaterialTheme.typography.headlineSmall)
        if (sub.isNotEmpty()) {
            Text(sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        }
        if (spark.size >= 2) {
            Sparkline(
                values = spark,
                color = NexColors.Accent,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(36.dp),
                maxValue = sparkMax,
            )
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

/** Mode adaptif dari engine. Teks ini menjelaskan efeknya pada server. */
@Composable
private fun ModeLine(mode: String) {
    val (text, color) = when (mode) {
        "saving" -> "Mode hemat: pengecekan layanan dan riwayat lebih jarang" to NexColors.Folder
        "critical" -> "Mode kritis: pengecekan layanan dibatasi" to NexColors.Danger
        else -> "Mode normal" to NexColors.TextSecondary
    }
    Text(
        text,
        color = color,
        style = MaterialTheme.typography.bodySmall,
        textAlign = TextAlign.Center,
    )
}

/** Pemberitahuan saat mode hemat aktif. Menyebut penyebabnya dengan angka nyata. */
@Composable
private fun SaverBanner() {
    val reasons = buildList {
        if (!PowerPolicy.charging && PowerPolicy.batteryPercent in 0..20) add("baterai ${PowerPolicy.batteryPercent}%")
        PowerPolicy.tempCelsius?.let { if (it >= 42f) add("suhu %.0f°C".format(it)) }
        if (PowerPolicy.thermalStatus >= 3) add("perangkat panas")
    }
    NexCard {
        Text("Mode hemat aktif", color = NexColors.Folder, style = MaterialTheme.typography.titleMedium)
        Text(
            "Pembaruan lebih jarang karena ${reasons.joinToString(", ")}. Server tetap berjalan.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
