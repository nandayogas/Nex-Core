package com.nex.vps

import android.net.TrafficStats
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

private const val NET_HISTORY = 30

/** Lebar minimal (dp) untuk tata letak dua kolom di tablet. */
private const val WIDE_LAYOUT_DP = 640

/**
 * Overview bergaya control room. Semua angka tetap berasal dari sumber nyata:
 * - Status, alamat, uptime, dan koneksi aktif dari engine.
 * - CPU, RAM, baterai, dan suhu dari engine (/api/status, kolom resources dan power).
 * - Storage dan jumlah core dari DeviceInfo. Riwayat RAM dikumpulkan dari sampel aplikasi.
 * - Kecepatan jaringan dari TrafficStats.
 * Data yang belum bisa dibaca ditampilkan "—", tidak diisi angka tiruan.
 * Warna titik status menunjukkan level: hijau normal, amber peringatan, merah kritis.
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

    // RAM dari /proc lebih akurat. Jika belum tersedia, pakai data DeviceInfo.
    val usedRamGb: Double? = when {
        ramTotalMb != null && ramAvailableMb != null -> (ramTotalMb - ramAvailableMb) / 1024.0
        else -> device?.let { it.totalRamGb - it.availRamGb }
    }
    val totalRamGb: Double? = ramTotalMb?.let { it / 1024.0 } ?: device?.totalRamGb
    val ramPercent: Float? = if (usedRamGb != null && totalRamGb != null && totalRamGb > 0.0) {
        (usedRamGb / totalRamGb * 100.0).toFloat()
    } else {
        null
    }

    val usedStorage = device?.let { it.storageTotalGb - it.storageFreeGb }
    val storagePercent: Float? = if (device != null && usedStorage != null && device.storageTotalGb > 0) {
        (usedStorage / device.storageTotalGb * 100).toFloat()
    } else {
        null
    }

    val uptimeText = uptimeSecs?.let { "%02d:%02d:%02d".format(it / 3600, it % 3600 / 60, it % 60) } ?: "—"
    val cpuSub = (device?.let { "${it.cpuCores} core" } ?: "belum tersedia") +
        (tempC?.let { " · %.0f°C".format(it) } ?: "")

    // Bagian-bagian Overview. Dipakai ulang di tata letak ponsel dan tablet.
    val hero: @Composable () -> Unit = {
        NexCard(verticalArrangement = Arrangement.spacedBy(12.dp)) {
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
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                StatChip(
                    title = "Uptime",
                    value = uptimeText,
                    sub = if (uptimeSecs != null) "sejak Start" else "server mati",
                    modifier = Modifier.weight(1f),
                )
                StatChip(
                    title = "Koneksi aktif",
                    value = activeClients?.toString() ?: "—",
                    sub = if (activeClients != null) "IP, 5 menit terakhir" else "server mati",
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }

    val metrics: @Composable () -> Unit = {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            RingTile(
                title = "CPU",
                percent = cpuPercent,
                centerText = cpuPercent?.let { "%.0f%%".format(it) } ?: "—",
                sub = cpuSub,
                modifier = Modifier.weight(1f),
            )
            MetricTile(
                title = "RAM",
                value = usedRamGb?.let { "%.1f GB".format(it) } ?: "—",
                sub = totalRamGb?.let { "dari %.1f GB".format(it) } ?: "",
                modifier = Modifier.weight(1f),
                spark = ramHistory,
                sparkMax = 1.0,
                dot = usageColor(ramPercent),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                title = "Storage",
                value = usedStorage?.let { "%.1f GB".format(it) } ?: "—",
                sub = device?.let { "dari %.1f GB".format(it.storageTotalGb) } ?: "",
                modifier = Modifier.weight(1f),
                dot = usageColor(storagePercent),
            )
            NetworkTile(Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                title = "Baterai",
                value = batteryPercent?.let { "$it%" } ?: "—",
                sub = when (charging) {
                    true -> "sedang dicas"
                    false -> "tidak dicas"
                    null -> "belum tersedia"
                },
                modifier = Modifier.weight(1f),
                dot = batteryColor(batteryPercent, charging),
            )
            MetricTile(
                title = "Suhu",
                value = tempC?.let { "%.1f°C".format(it) } ?: "—",
                sub = if (tempC != null) "sensor perangkat" else "belum tersedia",
                modifier = Modifier.weight(1f),
                dot = tempColor(tempC),
            )
        }
    }

    val controls: @Composable () -> Unit = {
        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)
    }

    val activity: @Composable () -> Unit = {
        ActivityCard(logs)
    }

    BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
        if (maxWidth >= WIDE_LAYOUT_DP.dp) {
            // Tablet: kiri berisi status dan kontrol, kanan berisi panel metrik.
            Row(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.Top,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    if (PowerPolicy.saverActive) SaverBanner()
                    hero()
                    controls()
                    activity()
                }
                Column(
                    modifier = Modifier.weight(1.4f),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    metrics()
                }
            }
        } else {
            // Ponsel: satu kolom, urutan seperti sketsa.
            Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
                if (PowerPolicy.saverActive) SaverBanner()
                hero()
                metrics()
                controls()
                activity()
            }
        }
    }
}

/** Warna level pemakaian. Ambang tampilan: 75% amber, 90% merah. */
private fun usageColor(percent: Float?): Color = when {
    percent == null -> NexColors.TextSecondary
    percent >= 90f -> NexColors.Danger
    percent >= 75f -> NexColors.Folder
    else -> NexColors.Online
}

/** Suhu: 42 C amber dan 45 C merah, sama dengan ambang mode hemat dan kritis. */
private fun tempColor(tempC: Float?): Color = when {
    tempC == null -> NexColors.TextSecondary
    tempC >= 45f -> NexColors.Danger
    tempC >= 42f -> NexColors.Folder
    else -> NexColors.Online
}

/** Baterai: saat dicas hijau. Tidak dicas: 20% amber dan 5% merah. */
private fun batteryColor(percent: Int?, charging: Boolean?): Color = when {
    percent == null -> NexColors.TextSecondary
    charging == true -> NexColors.Online
    percent <= 5 -> NexColors.Danger
    percent <= 20 -> NexColors.Folder
    else -> NexColors.Online
}

/** Warna baris log: error merah, peringatan amber, selainnya abu-abu. */
private fun logColor(line: String): Color = when {
    line.contains("error", ignoreCase = true) || line.contains("gagal", ignoreCase = true) -> NexColors.Danger
    line.contains("peringatan", ignoreCase = true) || line.contains("warn", ignoreCase = true) -> NexColors.Folder
    else -> NexColors.TextSecondary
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

/** Judul kartu dengan titik status kecil di depannya. */
@Composable
private fun TileTitle(title: String, dot: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(
            modifier = Modifier
                .size(7.dp)
                .clip(CircleShape)
                .background(dot),
        )
        Text(title, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
    }
}

@Composable
private fun MetricTile(
    title: String,
    value: String,
    sub: String,
    modifier: Modifier,
    spark: List<Double> = emptyList(),
    sparkMax: Double? = null,
    dot: Color = NexColors.TextSecondary,
) {
    NexCard(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        TileTitle(title, dot)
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

/** Kartu CPU dengan cincin pemakaian. Cincin kosong jika data belum tersedia. */
@Composable
private fun RingTile(
    title: String,
    percent: Float?,
    centerText: String,
    sub: String,
    modifier: Modifier,
) {
    NexCard(modifier = modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        TileTitle(title, usageColor(percent))
        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            UsageRing(
                percent = percent?.div(100f),
                centerText = centerText,
                modifier = Modifier.size(96.dp),
            )
        }
        Text(
            sub,
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
            textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** Dua angka ringkas di bagian atas Overview: uptime dan koneksi aktif. */
@Composable
private fun StatChip(title: String, value: String, sub: String, modifier: Modifier) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .background(NexColors.SurfaceRow)
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(title, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelSmall)
        Text(value, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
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
                containerColor = NexColors.Accent,
                contentColor = NexColors.BackgroundDeep,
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
                Text(it, color = logColor(it), style = MaterialTheme.typography.bodySmall)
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
