package com.nex.vps


import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable

@Composable
fun DeviceSection(info: DeviceInfo?) {
    Column {
        Text("Perangkat", style = MaterialTheme.typography.titleMedium)
        if (info == null) {
            Text("Membaca data perangkat...", style = MaterialTheme.typography.bodyMedium)
            return@Column
        }
        Text(
            "Profil: ${info.profile.label} (${info.profile.range})",
            style = MaterialTheme.typography.bodyMedium
        )
        Text(
            "RAM: ${"%.1f".format(info.totalRamGb)} GB total, ${"%.1f".format(info.availRamGb)} GB tersedia",
            style = MaterialTheme.typography.bodyMedium
        )
        Text("CPU: ${info.cpuCores} core, ABI ${info.abi}", style = MaterialTheme.typography.bodyMedium)
        Text(
            "Android ${info.androidVersion} (API ${info.apiLevel})",
            style = MaterialTheme.typography.bodyMedium
        )
        Text(
            "Penyimpanan: ${"%.1f".format(info.storageFreeGb)} GB kosong dari ${"%.1f".format(info.storageTotalGb)} GB",
            style = MaterialTheme.typography.bodyMedium
        )
        val batt = if (info.batteryPercent >= 0) "${info.batteryPercent}%" else "tidak diketahui"
        val chg = if (info.charging) ", sedang diisi" else ""
        Text("Baterai: $batt$chg", style = MaterialTheme.typography.bodyMedium)
        Text("Suhu: ${info.thermal}", style = MaterialTheme.typography.bodyMedium)
        info.warnings.forEach {
            Text("⚠ $it", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

