package com.nex.vps

import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Layar System: CPU, frekuensi, RAM, suhu, baterai, dan info perangkat. Semua nilai nyata:
 * - CPU, RAM, suhu, dan baterai dari engine (/api/status) atau DeviceInfo.
 * - Frekuensi CPU dibaca dari sysfs cpu0. Banyak perangkat membatasi akses ini, jadi bisa "belum tersedia".
 * - Versi kernel dari os.version, model dari Build.MODEL.
 * Daftar proses dan suhu per sensor belum ada karena butuh endpoint baru di engine.
 */
@Composable
fun SystemScreen(
    serverState: String,
    device: DeviceInfo?,
    uptimeSecs: Long?,
    cpuPercent: Float?,
    ramTotalMb: Long?,
    ramAvailableMb: Long?,
    batteryPercent: Int?,
    charging: Boolean?,
    tempC: Float?,
    onBack: () -> Unit,
) {
    BackHandler { onBack() }

    val cpuMhz = rememberCpuFreqMhz()

    // RAM dari /proc lebih akurat. Jika belum tersedia, pakai data DeviceInfo.
    val usedMb: Double? = if (ramTotalMb != null && ramAvailableMb != null) {
        (ramTotalMb - ramAvailableMb).toDouble()
    } else {
        device?.let { (it.totalRamGb - it.availRamGb) * 1024.0 }
    }
    val totalMb: Double? = ramTotalMb?.toDouble() ?: device?.let { it.totalRamGb * 1024.0 }
    val ramFraction: Float? = if (usedMb != null && totalMb != null && totalMb > 0.0) {
        (usedMb / totalMb).toFloat()
    } else {
        null
    }

    val (stateLabel, _) = serverStateLabel(serverState)
    val uptimeText = uptimeSecs?.let { "%02d:%02d:%02d".format(it / 3600, it % 3600 / 60, it % 60) } ?: "—"
    val cpuFreqText = cpuMhz?.let {
        if (it >= 1000) "%.2f GHz".format(it / 1000) else "%.0f MHz".format(it)
    } ?: "belum tersedia"
    val kernel = System.getProperty("os.version") ?: "—"

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        NexAppBar(title = "System", leading = NexIcon.BACK, onLeading = onBack)

        NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                UsageRing(
                    percent = cpuPercent?.div(100f),
                    centerText = cpuPercent?.let { "%.0f%%".format(it) } ?: "—",
                    modifier = Modifier.size(170.dp),
                )
                Text("Penggunaan CPU", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodyMedium)
            }
        }

        NexCard(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("Perangkat keras", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            InfoRow("Frekuensi CPU", cpuFreqText)
            InfoRow(
                "Pemakaian RAM",
                if (usedMb != null && totalMb != null) "%.0f MB / %.0f MB".format(usedMb, totalMb) else "—",
            )
            UsageBar(ramFraction, barColor(ramFraction))
            InfoRow("Suhu", tempC?.let { "%.1f°C".format(it) } ?: "belum tersedia")
            InfoRow(
                "Baterai",
                batteryPercent?.let { "$it%" } ?: "—",
                sub = when (charging) {
                    true -> "sedang dicas"
                    false -> "tidak dicas"
                    null -> null
                },
            )
        }

        NexCard(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("Info sistem", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            InfoRow("Versi Android", device?.androidVersion ?: "—")
            InfoRow("Model perangkat", Build.MODEL ?: "—")
            InfoRow("Arsitektur", device?.abi ?: "—")
            InfoRow("Versi kernel", kernel)
            InfoRow("Jumlah core", device?.cpuCores?.toString() ?: "—")
            InfoRow("Uptime server", uptimeText)
            InfoRow("Status server", stateLabel)
        }
    }
}

/** Baris label dan nilai. [sub] opsional, untuk keterangan kecil di bawah nilai. */
@Composable
private fun InfoRow(label: String, value: String, sub: String? = null) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            label,
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.weight(1f),
        )
        Column(horizontalAlignment = Alignment.End) {
            Text(value, color = NexColors.TextPrimary, style = MaterialTheme.typography.bodyMedium)
            sub?.let {
                Text(it, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

/** Batang pemakaian. Lebar mengikuti [fraction]; kosong jika data belum tersedia. */
@Composable
private fun UsageBar(fraction: Float?, color: Color) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(8.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(NexColors.SurfaceRow),
    ) {
        if (fraction != null) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction.coerceIn(0f, 1f))
                    .height(8.dp)
                    .background(color),
            )
        }
    }
}

/** Ambang tampilan yang sama dengan Overview: 75% amber, 90% merah. */
private fun barColor(fraction: Float?): Color = when {
    fraction == null -> NexColors.TextSecondary
    fraction >= 0.90f -> NexColors.Danger
    fraction >= 0.75f -> NexColors.Folder
    else -> NexColors.Online
}

/** Frekuensi CPU0 dalam MHz, dibaca tiap 2 detik. Null jika sysfs tidak bisa dibaca. */
@Composable
private fun rememberCpuFreqMhz(): Double? {
    var mhz by remember { mutableStateOf<Double?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            mhz = withContext(Dispatchers.IO) { readCpuFreqMhz() }
            PowerPolicy.pace(2000)
        }
    }
    return mhz
}

private fun readCpuFreqMhz(): Double? = try {
    // Nilai di sysfs dalam kHz.
    File("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        .readText()
        .trim()
        .toLongOrNull()
        ?.let { it / 1000.0 }
} catch (e: Exception) {
    null
}
