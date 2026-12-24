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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

private const val NET_HISTORY = 30

/** Batas sampel grafik di memori. Pada jeda sekitar 2 detik ini kira-kira satu jam. */
private const val MAX_SAMPLES = 1800

/** Jumlah baris aktivitas yang ditampilkan di dashboard. */
private const val ACTIVITY_LIMIT = 8

/** Lebar minimal (dp) untuk tata letak dua kolom di tablet. */
private const val WIDE_LAYOUT_DP = 640

/**
 * Overview bergaya control room, mengikuti referensi desain. Semua angka dan grafik tetap nyata:
 * - Status, alamat, uptime, dan koneksi aktif dari engine.
 * - CPU, RAM, baterai, dan suhu dari engine (/api/status, kolom resources dan power).
 * - Storage dan jumlah core dari DeviceInfo. Riwayat CPU, RAM, dan jaringan dikumpulkan dari
 *   sampel aplikasi selama layar ini terbuka.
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
    onOpenModule: (String) -> Unit = {},
    apiBase: String = "",
) {
    val running = serverState == "RUNNING"
    val busy = serverState == "STARTING" || serverState == "STOPPING"
    val (label, color) = serverStateLabel(serverState)

    // Sampel grafik: ber-timestamp, dan nilai yang belum tersedia tetap null (tidak diisi).
    val samples = remember { mutableStateListOf<MonitorSample>() }
    val net = rememberNetSampler()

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

    // Satu sampel tiap kali CPU atau RAM berubah. Waktu diambil dari jam perangkat saat nilai datang.
    LaunchedEffect(cpuPercent, ramPercent) {
        samples.add(
            MonitorSample(
                timeMs = System.currentTimeMillis(),
                cpu = cpuPercent?.toDouble(),
                ram = ramPercent?.toDouble(),
            ),
        )
        if (samples.size > MAX_SAMPLES) samples.removeAt(0)
    }

    val usedStorage = device?.let { it.storageTotalGb - it.storageFreeGb }
    val storagePercent: Float? = if (device != null && usedStorage != null && device.storageTotalGb > 0) {
        (usedStorage / device.storageTotalGb * 100).toFloat()
    } else {
        null
    }
    val storageSub = when {
        device == null -> ""
        storagePercent == null -> "dari %.1f GB".format(device.storageTotalGb)
        else -> "%.0f%% · dari %.1f GB".format(storagePercent, device.storageTotalGb)
    }

    val uptimeText = uptimeSecs?.let { "%02d:%02d:%02d".format(it / 3600, it % 3600 / 60, it % 60) } ?: "—"
    val cpuSub = (device?.let { "${it.cpuCores} core" } ?: "belum tersedia") +
        (tempC?.let { " · %.0f°C".format(it) } ?: "")
    val batteryValue = batteryPercent?.let { "$it%" } ?: "—"
    val batterySub = when (charging) {
        true -> "sedang dicas"
        false -> "tidak dicas"
        null -> "belum tersedia"
    }
    val tempValue = tempC?.let { "%.1f°C".format(it) } ?: "—"
    val tempSub = if (tempC != null) "sensor perangkat" else "belum tersedia"
    val health = healthOf(serverState, lastError, serverMode, PowerPolicy.saverActive)

    // Bagian-bagian Overview. Dipakai ulang di tata letak ponsel dan tablet.
    val hero: @Composable () -> Unit = {
        NexCard(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    "NEX HOME SERVER",
                    color = NexColors.TextPrimary,
                    style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold),
                    textAlign = TextAlign.Center,
                )
                Text(
                    "Your Android, Your Private Server.",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                )
                ServerIllustration(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(170.dp),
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
    }

    val healthCard: @Composable () -> Unit = {
        HealthCard(health)
    }

    val metrics: @Composable () -> Unit = {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            MetricTile(
                title = "CPU",
                value = cpuPercent?.let { "%.0f%%".format(it) } ?: "—",
                sub = cpuSub,
                modifier = Modifier.weight(1f),
                spark = samples.mapNotNull { it.cpu?.div(100.0) },
                sparkMax = 1.0,
                dot = usageColor(cpuPercent),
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
                sub = storageSub,
                modifier = Modifier.weight(1f),
                dot = usageColor(storagePercent),
            )
            MetricTile(
                title = "Network",
                value = net.down?.let { "↓ ${formatRate(it)}" } ?: "—",
                sub = net.up?.let { "↑ ${formatRate(it)} · perangkat" } ?: "belum tersedia",
                modifier = Modifier.weight(1f),
                spark = net.history.toList(),
            )
        }
    }

    val chips: @Composable () -> Unit = {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            StatChip(
                title = "Server uptime",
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
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
            StatChip(
                title = "Baterai",
                value = batteryValue,
                sub = batterySub,
                modifier = Modifier.weight(1f),
                dot = batteryColor(batteryPercent, charging),
            )
            StatChip(
                title = "Suhu",
                value = tempValue,
                sub = tempSub,
                modifier = Modifier.weight(1f),
                dot = tempColor(tempC),
            )
        }
    }

    val quick: @Composable () -> Unit = {
        QuickAccessPanel(onOpen = onOpenModule)
    }

    val services: @Composable () -> Unit = {
        ServicesPanel(base = apiBase, serverRunning = running)
    }

    val chart: @Composable () -> Unit = {
        LiveMonitoringChart(
            samples = samples.toList(),
            netText = net.down?.let { "↓ ${formatRate(it)}" } ?: "—",
        )
    }

    val controls: @Composable () -> Unit = {
        ControlRow(running = running, busy = busy, onStart = onStart, onStop = onStop, onRestart = onRestart)
    }

    val activity: @Composable () -> Unit = {
        ActivityCard(logs)
    }

    BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
        if (maxWidth >= WIDE_LAYOUT_DP.dp) {
            // Tablet: kiri berisi status, kanan berisi metrik, grafik, dan ringkasan.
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
                    healthCard()
                    controls()
                    activity()
                }
                Column(
                    modifier = Modifier.weight(1.4f),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    metrics()
                    chips()
                    chart()
                    quick()
                    services()
                }
            }
        } else {
            // Ponsel: satu kolom, urutan seperti referensi.
            Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
                if (PowerPolicy.saverActive) SaverBanner()
                hero()
                healthCard()
                metrics()
                chips()
                chart()
                controls()
                quick()
                services()
                activity()
            }
        }
    }
}

/** Sampel kecepatan jaringan perangkat. Dikumpulkan selama Overview terbuka. */
private class NetSampler {
    var down by mutableStateOf<Double?>(null)
    var up by mutableStateOf<Double?>(null)
    val history = mutableStateListOf<Double>()
}

/**
 * Mengambil selisih byte TrafficStats tiap 2 detik. Angka ini untuk seluruh perangkat, bukan
 * hanya aplikasi. Jika perangkat tidak mendukung statistik ini (nilai -1), hasilnya null.
 */
@Composable
private fun rememberNetSampler(): NetSampler {
    val sampler = remember { NetSampler() }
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
                sampler.down = null
                sampler.up = null
            } else {
                val down = ((rx - lastRx) / seconds).coerceAtLeast(0.0)
                sampler.down = down
                sampler.up = ((tx - lastTx) / seconds).coerceAtLeast(0.0)
                sampler.history.add(down)
                if (sampler.history.size > NET_HISTORY) sampler.history.removeAt(0)
            }
            lastRx = rx
            lastTx = tx
            lastTime = now
        }
    }
    return sampler
}

private data class HealthInfo(val title: String, val detail: String, val color: Color)

/** Kesimpulan status dari kondisi nyata: state engine, error terbaru, dan mode adaptif. */
private fun healthOf(serverState: String, lastError: String?, serverMode: String?, saver: Boolean): HealthInfo = when {
    serverState == "ERROR" -> HealthInfo("Ada error", lastError ?: "Lihat log di bawah", NexColors.Danger)
    serverState == "STOPPED" -> HealthInfo("Server berhenti", "Tekan Start untuk menjalankan server", NexColors.TextSecondary)
    serverState != "RUNNING" -> HealthInfo("Sedang diproses", "Server sedang berpindah status", NexColors.Accent)
    serverMode == "critical" -> HealthInfo("Mode kritis", "Pengecekan layanan dibatasi", NexColors.Danger)
    saver || serverMode == "saving" -> HealthInfo("Mode hemat aktif", "Pembaruan lebih jarang, server tetap berjalan", NexColors.Folder)
    else -> HealthInfo("Sistem sehat", "Server berjalan normal", NexColors.Online)
}

@Composable
private fun HealthCard(info: HealthInfo) {
    NexCard {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .background(info.color.copy(alpha = 0.18f)),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .size(14.dp)
                        .clip(CircleShape)
                        .background(info.color),
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(info.title, color = info.color, style = MaterialTheme.typography.titleMedium)
                Text(info.detail, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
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
/** Satu baris aktivitas. Format dari MainActivity: "LEVEL  pesan", dengan dua spasi sebagai pemisah. */
private data class ActivityItem(val level: String, val message: String)

private fun parseActivity(line: String): ActivityItem {
    val idx = line.indexOf("  ")
    return if (idx > 0) {
        ActivityItem(line.substring(0, idx).lowercase(), line.substring(idx + 2).trim())
    } else {
        ActivityItem("info", line.trim())
    }
}

/** Warna berdasarkan level dari engine, bukan dari kata di dalam pesan. */
private fun levelColor(level: String): Color = when (level) {
    "error" -> NexColors.Danger
    "warn", "warning" -> NexColors.Folder
    else -> NexColors.TextSecondary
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

/** Kartu metrik dengan grafik kecil. Grafik tetap menyediakan ruang walau sampel belum cukup. */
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
        Text(sub.ifEmpty { " " }, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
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

/** Kotak angka ringkas: uptime, koneksi, baterai, dan suhu. */
@Composable
private fun StatChip(
    title: String,
    value: String,
    sub: String,
    modifier: Modifier,
    dot: Color = NexColors.TextSecondary,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .background(NexColors.SurfaceRow)
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        TileTitle(title, dot)
        Text(value, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun LegendDot(label: String, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(
            modifier = Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(color),
        )
        Text(label, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelSmall)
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
    // Log engine berurutan dari yang lama ke yang baru. Tampilkan yang terbaru, terbaru di atas.
    val items = logs.lines()
        .filter { it.isNotBlank() }
        .takeLast(ACTIVITY_LIMIT)
        .map { parseActivity(it) }
        .reversed()
    // Hitungan ini hanya dari baris yang sedang ditampilkan, bukan dari seluruh riwayat.
    val errors = items.count { it.level == "error" }
    val warnings = items.count { it.level == "warn" || it.level == "warning" }

    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Text(
                "Aktivitas terbaru",
                color = NexColors.TextPrimary,
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.weight(1f),
            )
            if (errors > 0 || warnings > 0) {
                Text(
                    "$errors error · $warnings peringatan",
                    color = if (errors > 0) NexColors.Danger else NexColors.Folder,
                    style = MaterialTheme.typography.labelSmall,
                )
            }
        }
        if (items.isEmpty()) {
            Text("(belum ada log)", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        } else {
            items.forEach { item ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Text(
                        item.level.uppercase(),
                        color = levelColor(item.level),
                        style = MaterialTheme.typography.labelSmall,
                    )
                    Text(
                        item.message,
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.weight(1f),
                    )
                }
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
