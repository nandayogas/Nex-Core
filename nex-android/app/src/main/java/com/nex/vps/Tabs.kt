package com.nex.vps

import android.content.Context
import android.net.TrafficStats
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.nex.vps.ui.theme.NexColors
import java.net.ConnectException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * Tab Cloud: pemakaian penyimpanan perangkat (nyata), kartu Cloud Anda, dan daftar folder di server.
 * Daftar folder membutuhkan login admin, sama seperti File Manager.
 */
@Composable
fun CloudTab(base: String, device: DeviceInfo?, serverRunning: Boolean, onOpenFiles: () -> Unit) {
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

    NexCard(onClick = onOpenFiles, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IconBubble(NexIcon.CLOUD, NexColors.Primary)
            Column(modifier = Modifier.weight(1f)) {
                Text("Cloud Anda", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(
                    "Simpan file dengan aman di server pribadi Anda.",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }

    CloudFolders(base = base, serverRunning = serverRunning)

    Button(
        onClick = onOpenFiles,
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = ButtonDefaults.buttonColors(containerColor = NexColors.Primary),
    ) { Text("Upload File") }
}

/** Login admin, lalu daftar isi root penyimpanan dan pemakaian dari server. Hanya data nyata dari API. */
@Composable
private fun CloudFolders(base: String, serverRunning: Boolean) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var entries by remember { mutableStateOf<List<FileItem>>(emptyList()) }
    var usedBytes by remember { mutableStateOf<Long?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = null
            try {
                val result = withContext(Dispatchers.IO) { work() }
                onOk(result)
            } catch (e: ApiException) {
                if (e.code == 401) token = null
                message = e.message
            } catch (e: ConnectException) {
                message = "Server belum berjalan. Tekan Start dulu."
            } catch (e: Exception) {
                message = e.message ?: "Terjadi kesalahan."
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(token, serverRunning) {
        val t = token ?: return@LaunchedEffect
        if (!serverRunning) return@LaunchedEffect
        call({
            val list = FileApi.list(base, t, "")
            list to storageUsed(base, t)
        }) { (list, used) ->
            entries = list
            usedBytes = used
        }
    }

    val current = token
    if (current == null) {
        NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Folder di server", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            Text(
                "Masuk dengan password admin untuk melihat folder dan pemakaian penyimpanan server.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password admin") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                enabled = !busy && password.isNotEmpty() && serverRunning,
                onClick = {
                    call({ FileApi.login(base, password) }) {
                        token = it
                        password = ""
                    }
                },
            ) { Text("Masuk") }
            if (!serverRunning) {
                Text("Server belum berjalan. Tekan Start di Home.", color = NexColors.TextSecondary)
            }
            message?.let { Text(it, color = NexColors.Danger, style = MaterialTheme.typography.bodySmall) }
        }
        return
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Folder di server", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(
                    usedBytes?.let { "Terpakai di server: ${formatBytes(it)}" } ?: "Memuat pemakaian...",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            TextButton(onClick = { token = null; entries = emptyList(); usedBytes = null }) {
                Text("Keluar", color = NexColors.Danger)
            }
        }
        message?.let { Text(it, color = NexColors.Danger, style = MaterialTheme.typography.bodySmall) }
        if (entries.isEmpty() && !busy) {
            Text("Belum ada file atau folder.", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        }
        entries.take(8).forEach { entry ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                NexIconView(
                    if (entry.isDir) NexIcon.FOLDER else NexIcon.FILE,
                    if (entry.isDir) NexColors.Folder else NexColors.Accent,
                    Modifier.size(28.dp),
                )
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        entry.name,
                        color = NexColors.TextPrimary,
                        style = MaterialTheme.typography.bodyLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        if (entry.isDir) "Folder" else formatBytes(entry.size),
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
}

/** Pemakaian penyimpanan server dari endpoint /api/storage. */
private fun storageUsed(base: String, token: String): Long {
    val c = FileApi.conn(Net.url(base, "/api/storage"), "GET", token)
    try {
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText()).getLong("used_bytes")
    } finally {
        c.disconnect()
    }
}

/** Tab Tools: daftar alat yang sudah tersedia. */
@Composable
fun ToolsTab(onWebHosting: () -> Unit, onAppManager: () -> Unit, onDevTools: () -> Unit) {
    ToolItem(NexIcon.NETWORK, "Web Hosting", "Hosting situs statis dari folder sites/", onWebHosting)
    ToolItem(NexIcon.TOOLS, "App Manager", "Layanan server: aktifkan atau matikan", onAppManager)
    ToolItem(NexIcon.CODE, "Developer Tools", "Uji endpoint API dan lihat request", onDevTools)
}

@Composable
private fun ToolItem(icon: NexIcon, title: String, subtitle: String, onClick: () -> Unit) {
    NexCard(verticalArrangement = Arrangement.spacedBy(4.dp), onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IconBubble(icon, NexColors.Primary)
            Column(modifier = Modifier.weight(1f)) {
                Text(title, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(subtitle, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
            NexIconView(NexIcon.CHEVRON, NexColors.TextSecondary, Modifier.size(18.dp))
        }
    }
}

/**
 * Tab Network Center: IP Wi-Fi, traffic hari ini, daftar koneksi, Port Manager, dan akses LAN.
 * Remote access belum punya sumber data, jadi barisnya tampil nonaktif.
 */
@Composable
fun NetworkTab(
    lan: Boolean,
    lanAddress: String?,
    onLanChange: (Boolean) -> Unit,
    message: String,
    port: String,
    onPortChange: (String) -> Unit,
    activeClients: Int? = null,
    serverRunning: Boolean = false,
    tailscale: Boolean = false,
    tailscaleAddress: String? = null,
    onTailscaleChange: (Boolean) -> Unit = {},
) {
    var portOpen by remember { mutableStateOf(false) }

    IpAddressCard()
    TrafficTodayCard()

    NexCard(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text("Jaringan", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        NetworkRow(
            icon = NexIcon.NETWORK,
            title = "Koneksi aktif",
            value = if (serverRunning) "${activeClients ?: 0} IP" else "server mati",
        )
        NetworkRow(
            icon = NexIcon.SETTINGS,
            title = "Port server",
            value = port.ifEmpty { "—" },
            onClick = { portOpen = !portOpen },
        )
        NetworkRow(
            icon = NexIcon.SHIELD,
            title = "Remote access",
            value = if (tailscale) "Tailscale aktif" else "Tidak aktif",
            enabled = tailscale,
        )
    }

    if (portOpen) {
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
    }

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

    NexCard {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Akses via Tailscale (VPN)", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(
                    "Hanya perangkat di akun Tailscale Anda yang bisa membuka server. Traffic terenkripsi WireGuard. Akses LAN otomatis dimatikan.",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Switch(checked = tailscale, onCheckedChange = onTailscaleChange)
        }
    }

    if (tailscale) {
        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Alamat Tailscale", color = NexColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
            Text(
                tailscaleAddress ?: "Tailscale belum terhubung di perangkat ini",
                color = NexColors.Accent,
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                "Buka aplikasi Tailscale di perangkat lain dan pastikan keduanya terhubung. Berlaku saat Start berikutnya.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
        }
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
}

@Composable
private fun NetworkRow(
    icon: NexIcon,
    title: String,
    value: String,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
) {
    val tint = if (enabled) NexColors.TextPrimary else NexColors.TextSecondary
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = 10.dp),
    ) {
        IconBubble(icon, if (enabled) NexColors.Primary else NexColors.SurfaceRow)
        Text(title, color = tint, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Text(value, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodyMedium)
        if (onClick != null) NexIconView(NexIcon.CHEVRON, NexColors.TextSecondary, Modifier.size(18.dp))
    }
}

/** Tab Settings: profil perangkat, lalu baris menu yang membuka info, diagnosis, log, dan tentang aplikasi. */
@Composable
fun SettingsTab(device: DeviceInfo?, diag: Diagnostics?, logs: String, versionName: String) {
    var open by remember { mutableStateOf<String?>(null) }
    val model = Build.MODEL.ifBlank { "Perangkat" }

    NexCard(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .background(NexColors.Primary),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    model.first().uppercase(),
                    color = NexColors.TextPrimary,
                    style = MaterialTheme.typography.titleLarge,
                )
            }
            Column {
                Text(model, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text("Admin · perangkat ini", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
        }
    }

    SettingsRow(NexIcon.SETTINGS, "Info perangkat", "RAM, CPU, storage, dan baterai", open == "device") {
        open = if (open == "device") null else "device"
    }
    if (open == "device") {
        NexCard { DeviceSection(device) }
    }

    SettingsRow(NexIcon.SHIELD, "Diagnosis", "Izin notifikasi dan status layanan", open == "diag") {
        open = if (open == "diag") null else "diag"
    }
    if (open == "diag") {
        NexCard { DiagnosticsSection(diag) }
        BatteryReliabilityCard()
    }

    SettingsRow(NexIcon.FILE, "Log server", "Riwayat engine terbaru", open == "logs") {
        open = if (open == "logs") null else "logs"
    }
    if (open == "logs") {
        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(
                logs.ifEmpty { "(belum ada log)" },
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
            )
        }
    }

    SettingsRow(NexIcon.FILE, "Backup dan pemulihan", "Ekspor atau pulihkan data terenkripsi", open == "backup") {
        open = if (open == "backup") null else "backup"
    }
    if (open == "backup") {
        BackupSection()
    }
    SettingsRow(NexIcon.HOME, "Tentang NEX VPS", "Versi $versionName", open == "about") {
        open = if (open == "about") null else "about"
    }
    if (open == "about") {
        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("NEX VPS $versionName", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            Text(
                "Your Android. Your Private Infrastructure.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

@Composable
private fun SettingsRow(icon: NexIcon, title: String, subtitle: String, expanded: Boolean, onClick: () -> Unit) {
    NexCard(onClick = onClick) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IconBubble(icon, NexColors.Primary)
            Column(modifier = Modifier.weight(1f)) {
                Text(title, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(subtitle, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
            NexIconView(NexIcon.CHEVRON, NexColors.TextSecondary, Modifier.size(18.dp))
        }
    }
}

/** Lingkaran ungu kecil berisi ikon, dipakai di setiap baris menu. */
@Composable
fun IconBubble(icon: NexIcon, background: androidx.compose.ui.graphics.Color) {
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(background.copy(alpha = 0.25f)),
        contentAlignment = Alignment.Center,
    ) {
        NexIconView(icon, NexColors.PrimaryLight, Modifier.size(20.dp))
    }
}

/** IP address Wi-Fi perangkat, diperbarui tiap 5 detik. Null berarti Wi-Fi belum terhubung. */
@Composable
private fun IpAddressCard() {
    var ip by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            ip = LanAddress.wifiIpv4()
            PowerPolicy.pace(5000)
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
            PowerPolicy.pace(5000)
        }
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Traffic hari ini", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(
                "↓ ${downToday?.let { formatTraffic(it) } ?: "—"}",
                color = NexColors.Online,
                style = MaterialTheme.typography.titleLarge,
            )
            Text(
                "↑ ${upToday?.let { formatTraffic(it) } ?: "—"}",
                color = NexColors.PrimaryLight,
                style = MaterialTheme.typography.titleLarge,
            )
        }
        Text(
            "Seluruh perangkat, dihitung sejak aplikasi membaca data hari ini.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

private const val TRAFFIC_PREFS = "nex_traffic"

private fun formatTraffic(b: Long): String = when {
    b < 1024 -> "$b B"
    b < 1024L * 1024 -> "%.1f KB".format(b / 1024.0)
    b < 1024L * 1024 * 1024 -> "%.1f MB".format(b / (1024.0 * 1024))
    else -> "%.2f GB".format(b / (1024.0 * 1024 * 1024))
}

private fun formatBytes(b: Long): String = when {
    b < 1024 -> "$b B"
    b < 1024L * 1024 -> "%.1f KB".format(b / 1024.0)
    b < 1024L * 1024 * 1024 -> "%.1f MB".format(b / (1024.0 * 1024))
    else -> "%.2f GB".format(b / (1024.0 * 1024 * 1024))
}

/**
 * Keandalan layanan latar belakang. Android bisa menghentikan proses saat layar mati lama
 * jika aplikasi dibatasi optimasi baterai. Kartu ini menunjukkan status itu dan membuka pengaturannya.
 */
@Composable
fun BatteryReliabilityCard() {
    val context = LocalContext.current
    fun unrestricted(): Boolean {
        val pm = context.getSystemService(android.os.PowerManager::class.java)
        return pm.isIgnoringBatteryOptimizations(context.packageName)
    }
    var ok by remember { mutableStateOf(unrestricted()) }
    LaunchedEffect(Unit) {
        while (true) {
            ok = unrestricted()
            PowerPolicy.pace(5000)
        }
    }
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Keandalan server", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Text(
            if (ok) "Optimasi baterai: tidak membatasi NEX VPS. Server lebih stabil saat layar mati."
            else "Optimasi baterai: NEX VPS dibatasi sistem. Server bisa berhenti saat layar mati lama.",
            color = if (ok) NexColors.Online else NexColors.Folder,
            style = MaterialTheme.typography.bodySmall,
        )
        if (!ok) {
            OutlinedButton(onClick = {
                context.startActivity(
                    android.content.Intent(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                        .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
                )
            }) { Text("Buka pengaturan baterai") }
        }
    }
}
