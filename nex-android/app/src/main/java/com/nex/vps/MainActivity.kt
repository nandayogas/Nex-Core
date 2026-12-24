package com.nex.vps

import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import com.nex.vps.ui.theme.NexTheme
import java.io.File
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

// Hanya loopback secara default. Akses LAN harus dinyalakan manual lewat switch.
private const val BIND_ADDR = "127.0.0.1:8080"
private const val DEFAULT_PORT = 8080
private const val KEY_PORT = "server_port"
private const val KEY_LAN = "lan_enabled"
private const val KEY_TAILSCALE = "tailscale_enabled"
private const val REQ_NOTIF = 100

private fun prefs(ctx: Context) = ctx.getSharedPreferences("nex_prefs", Context.MODE_PRIVATE)

class MainActivity : ComponentActivity() {
    private val notifPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {
            // Lanjut ke izin baterai setelah jawaban notifikasi, apa pun jawabannya.
            askBatteryExemption()
        }

    override fun onDestroy() {
        PowerPolicy.stop(this)
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        PowerPolicy.start(this)
        lifecycle.addObserver(androidx.lifecycle.LifecycleEventObserver { _, event ->
            when (event) {
                androidx.lifecycle.Lifecycle.Event.ON_START -> PowerPolicy.foreground = true
                androidx.lifecycle.Lifecycle.Event.ON_STOP -> PowerPolicy.foreground = false
                else -> Unit
            }
        })
        // Database log harus di folder aplikasi yang pasti bisa ditulis.
        if (NativeBridge.isLoaded) {
            NativeBridge.nativeInit(File(filesDir, "nex.db").absolutePath)
        }
        Net.init(this)
        ServerService.ensureChannel(this)
        askPermissionsAutomatically()
        setContent {
            NexTheme {
                Surface(Modifier.fillMaxSize()) {
                    ServerScreen()
                }
            }
        }
    }

    /** Izin notifikasi dulu, lalu izin baterai, tanpa perlu tombol. */
    private fun askPermissionsAutomatically() {
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            askBatteryExemption()
        }
    }

    /** Menampilkan dialog sistem "Izinkan" untuk tidak dibatasi baterai, sampai diizinkan. */
    private fun askBatteryExemption() {
        val pm = getSystemService(PowerManager::class.java)
        if (pm.isIgnoringBatteryOptimizations(packageName)) return
        startActivity(
            Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:$packageName"))
        )
    }
}

@Composable
fun ServerScreen() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf("TIDAK DIKETAHUI") }
    var addr by remember { mutableStateOf(BIND_ADDR) }
    var lastError by remember { mutableStateOf<String?>(null) }
    var uptime by remember { mutableStateOf<Long?>(null) }
    var clients by remember { mutableStateOf<Int?>(null) }
    var cpuPercent by remember { mutableStateOf<Float?>(null) }
    var ramTotalMb by remember { mutableStateOf<Long?>(null) }
    var ramAvailableMb by remember { mutableStateOf<Long?>(null) }
    var batteryPercent by remember { mutableStateOf<Int?>(null) }
    var charging by remember { mutableStateOf<Boolean?>(null) }
    var tempC by remember { mutableStateOf<Float?>(null) }
    var serverMode by remember { mutableStateOf<String?>(null) }
    var logs by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var device by remember { mutableStateOf<DeviceInfo?>(null) }
    // Riwayat pemakaian RAM dari sampel aplikasi, untuk grafik di Dashboard (0..1).
    var ramHistory by remember { mutableStateOf(listOf<Double>()) }
    val versionName = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }
            .getOrNull() ?: "-"
    }
    var diag by remember { mutableStateOf<Diagnostics?>(null) }
    var lan by remember { mutableStateOf(prefs(context).getBoolean(KEY_LAN, false)) }
    var tailscale by remember { mutableStateOf(prefs(context).getBoolean(KEY_TAILSCALE, false)) }
    var tailscaleIp by remember { mutableStateOf<String?>(null) }
    var lanIp by remember { mutableStateOf<String?>(null) }
    var portText by remember {
        mutableStateOf(prefs(context).getInt(KEY_PORT, DEFAULT_PORT).toString())
    }
    // Tanpa root, aplikasi hanya boleh memakai port 1024 ke atas.
    val port = portText.toIntOrNull()?.takeIf { it in 1024..65535 }
    var tab by remember { mutableStateOf(NexTab.HOME) }
    var showFiles by remember { mutableStateOf(false) }
    var showSites by remember { mutableStateOf(false) }
    var showApps by remember { mutableStateOf(false) }
    var showDev by remember { mutableStateOf(false) }
    var showDb by remember { mutableStateOf(false) }
    var showSecurity by remember { mutableStateOf(false) }
    var showPhotos by remember { mutableStateOf(false) }
    var showSystem by remember { mutableStateOf(false) }
    var showHub by remember { mutableStateOf(false) }
    var showMedia by remember { mutableStateOf(false) }

    LanDiscovery(
        active = lan && lanIp != null && uptime != null,
        port = addr.substringAfterLast(':').toIntOrNull() ?: 8080,
    )

    fun refresh() {
        if (!NativeBridge.isLoaded) {
            state = "LIBRARY TIDAK DIMUAT"
            message = NativeBridge.error ?: ""
            return
        }
        val status = JSONObject(NativeBridge.nativeStatus())
        state = status.optString("state")
        uptime = if (status.isNull("uptime_secs")) null else status.optLong("uptime_secs")
        clients = if (status.isNull("active_clients")) null else status.optInt("active_clients")
        // Data RAM dan CPU nyata dari /proc (Phase 8). Kolom kosong berarti belum bisa dibaca.
        val res = status.optJSONObject("resources")
        cpuPercent = res?.takeIf { !it.isNull("cpu_percent") }?.optDouble("cpu_percent")?.toFloat()
        ramTotalMb = res?.takeIf { !it.isNull("ram_total_mb") }?.optLong("ram_total_mb")
        ramAvailableMb = res?.takeIf { !it.isNull("ram_available_mb") }?.optLong("ram_available_mb")
        // Baterai dan suhu dari engine (sysfs, atau nilai dari Android jika sysfs tidak bisa dibaca).
        val power = status.optJSONObject("power")
        batteryPercent = power?.takeIf { !it.isNull("battery_percent") }?.optInt("battery_percent")
        charging = power?.takeIf { !it.isNull("charging") }?.optBoolean("charging")
        tempC = power?.takeIf { !it.isNull("temp_c") }?.optDouble("temp_c")?.toFloat()
        // Mode adaptif dari engine: normal, saving, atau critical.
        serverMode = if (status.isNull("mode")) null else status.optString("mode")
        if (!status.isNull("addr")) addr = status.optString("addr")
        lastError = if (status.isNull("last_error")) null else status.optString("last_error")

        val arr = JSONArray(NativeBridge.nativeLogs())
        logs = (0 until arr.length()).joinToString("\n") { i ->
            val item = arr.getJSONObject(i)
            "${item.optString("level")}  ${item.optString("message")}"
        }
    }

    // Segarkan status dan log setiap 2 detik, perangkat dan diagnosis setiap 6 detik.
    LaunchedEffect(Unit) {
        var tick = 0
        while (true) {
            // Panggilan engine dan sistem dijalankan di thread IO supaya layar tidak tersendat.
            withContext(Dispatchers.IO) {
                refresh()
                lanIp = LanAddress.wifiIpv4()
                tailscaleIp = TailscaleAddress.ipv4()
                diag = DiagnosticsCollector.collect(context)
                if (tick % 3 == 0) {
                    val d = DeviceDetector.collect(context)
                    device = d
                    if (d.totalRamGb > 0.0) {
                        ramHistory = (ramHistory + (d.totalRamGb - d.availRamGb) / d.totalRamGb).takeLast(30)
                    }
                }
            }
            tick++
            PowerPolicy.pace(2000)
        }
    }

    fun startServer() {
        message = ""
        if (port == null) {
            message = "Port harus angka 1024 sampai 65535. Ubah di tab Network."
            return
        }
        // Tailscale diutamakan. Server hanya bisa mengikat satu alamat, dan switch lain saling meniadakan.
        val bind: String? = when {
            tailscale -> {
                val ip = TailscaleAddress.ipv4()
                if (ip == null) {
                    message = "Tailscale belum terhubung di perangkat ini. Buka aplikasi Tailscale dan pastikan statusnya Connected."
                    null
                } else {
                    "$ip:$port"
                }
            }
            lan -> {
                val ip = LanAddress.wifiIpv4()
                if (ip == null) {
                    message = "Wi-Fi belum terhubung. Sambungkan Wi-Fi, atau matikan Akses LAN."
                    null
                } else {
                    "$ip:$port"
                }
            }
            else -> "127.0.0.1:$port"
        }
        if (bind != null) ServerService.start(context, bind)
    }

    fun stopServer() {
        message = ""
        ServerService.stop(context)
    }

    fun restartServer() {
        scope.launch {
            stopServer()
            // Tunggu sampai engine benar-benar berhenti, maksimal 5 detik, baru start lagi.
            var waited = 0
            while (state != "STOPPED" && state != "ERROR" && waited < 25) {
                delay(200)
                waited++
            }
            startServer()
        }
    }

    // Layar penuh untuk alat yang dibuka dari tab Cloud dan Tools.
    if (showSystem) {
        SystemScreen(
            serverState = state,
            device = device,
            uptimeSecs = uptime,
            cpuPercent = cpuPercent,
            ramTotalMb = ramTotalMb,
            ramAvailableMb = ramAvailableMb,
            batteryPercent = batteryPercent,
            charging = charging,
            tempC = tempC,
            onBack = { showSystem = false },
        )
        return
    }
    if (showFiles) {
        FileManagerScreen(base = addr, onBack = { showFiles = false })
        return
    }
    if (showPhotos) {
        PhotoScreen(base = addr, onBack = { showPhotos = false })
        return
    }
    if (showMedia) {
        MediaScreen(base = addr, onBack = { showMedia = false })
        return
    }
    if (showSites) {
        WebHostingScreen(base = addr, onBack = { showSites = false })
        return
    }
    if (showApps) {
        AppManagerScreen(base = addr, onBack = { showApps = false })
        return
    }
    if (showHub) {
        HubScreen(base = addr, onBack = { showHub = false })
        return
    }
    if (showSecurity) {
        SecurityScreen(base = addr, onBack = { showSecurity = false })
        return
    }
    if (showDb) {
        DbScreen(base = addr, onBack = { showDb = false })
        return
    }
    if (showDev) {
        DevToolsScreen(base = addr, onBack = { showDev = false }, onOpenDb = { showDev = false; showDb = true })
        return
    }

    val drawer = androidx.compose.material3.rememberDrawerState(androidx.compose.material3.DrawerValue.Closed)
    val menuScope = androidx.compose.runtime.rememberCoroutineScope()
    val menu = listOf(
        DrawerEntry("Dashboard", tab == NexTab.HOME) { tab = NexTab.HOME },
        DrawerEntry("System", false) { showSystem = true },
        DrawerEntry("Cloud Storage", tab == NexTab.CLOUD) { tab = NexTab.CLOUD },
        DrawerEntry("File Manager", false) { showFiles = true },
        DrawerEntry("Foto", false) { showPhotos = true },
        DrawerEntry("Media", false) { showMedia = true },
        DrawerEntry("App Manager", false) { showApps = true },
        DrawerEntry("Web Hosting", false) { showSites = true },
        DrawerEntry("Developer Tools", false) { showDev = true },
        DrawerEntry("Database", false) { showDb = true },
        DrawerEntry("Device Hub", false) { showHub = true },
        DrawerEntry("Security Center", false) { showSecurity = true },
        DrawerEntry("Network Center", tab == NexTab.NETWORK) { tab = NexTab.NETWORK },
        DrawerEntry("Settings", tab == NexTab.SETTINGS) { tab = NexTab.SETTINGS },
    )

    // Pemetaan akses cepat dashboard ke layar yang sudah ada. Kunci yang tidak dikenal diabaikan.
    fun openModule(key: String) {
        when (key) {
            "storage" -> showFiles = true
            "photo" -> showPhotos = true
            "media" -> showMedia = true
            "network" -> tab = NexTab.NETWORK
            "apps" -> showApps = true
            "hosting" -> showSites = true
            "security" -> showSecurity = true
        }
    }

    NexDrawer(drawer, menu) {
    Scaffold(
        containerColor = NexColors.Background,
        bottomBar = { NexBottomBar(selected = tab, onSelect = { tab = it }) },
    ) { inner ->
        Column(
            modifier = Modifier
                .padding(inner)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // Hitungan dari log yang sudah dimuat. Format baris: "LEVEL  pesan".
            val errorCount = logs.lines().count { it.startsWith("ERROR  ") }
            val warnCount = logs.lines().count { it.startsWith("WARN  ") }
            val alertBadge: @Composable () -> Unit = { AlertBadge(errorCount, warnCount) }
            NexAppBar(
                title = "NEX VPS",
                leading = NexIcon.HAMBURGER,
                onLeading = { menuScope.launch { drawer.open() } },
                trailing = if (errorCount + warnCount > 0) alertBadge else null,
            )
            if (tab == NexTab.HOME) {
                Text(
                    "Your Android. Your Private Infrastructure.",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }

            when (tab) {
                NexTab.HOME -> {
                    DashboardScreen(
                        serverState = state,
                        address = if (state == "RUNNING") addr else null,
                        lastError = lastError,
                        uptimeSecs = uptime,
                        activeClients = clients,
                        device = device,
                        logs = logs,
                        ramHistory = ramHistory,
                        cpuPercent = cpuPercent,
                        ramTotalMb = ramTotalMb,
                        ramAvailableMb = ramAvailableMb,
                        batteryPercent = batteryPercent,
                        charging = charging,
                        tempC = tempC,
                        serverMode = serverMode,
                        onStart = { startServer() },
                        onStop = { stopServer() },
                        onRestart = { restartServer() },
                        onOpenModule = { openModule(it) },
                        apiBase = addr,
                    )
                    if (message.isNotEmpty()) {
                        Text(message, color = NexColors.Danger, style = MaterialTheme.typography.bodyMedium)
                    }
                }
                NexTab.CLOUD -> CloudTab(
                    base = addr,
                    device = device,
                    serverRunning = state == "RUNNING",
                    onOpenFiles = { showFiles = true },
                )
                NexTab.TOOLS -> ToolsTab(
                    onWebHosting = { showSites = true },
                    onAppManager = { showApps = true },
                    onDevTools = { showDev = true },
                )
                NexTab.NETWORK -> NetworkTab(
                    lan = lan,
                    lanAddress = if (lan) Net.url("${lanIp ?: "Wi-Fi belum terhubung"}:${port ?: "?"}") else null,
                    onLanChange = {
                        lan = it
                        prefs(context).edit().putBoolean(KEY_LAN, it).apply()
                        if (it && tailscale) {
                            tailscale = false
                            prefs(context).edit().putBoolean(KEY_TAILSCALE, false).apply()
                        }
                    },
                    tailscale = tailscale,
                    tailscaleAddress = tailscaleIp?.let { Net.url("$it:${port ?: DEFAULT_PORT}") },
                    onTailscaleChange = {
                        tailscale = it
                        prefs(context).edit().putBoolean(KEY_TAILSCALE, it).apply()
                        if (it && lan) {
                            lan = false
                            prefs(context).edit().putBoolean(KEY_LAN, false).apply()
                        }
                    },
                    message = message,
                    port = portText,
                    activeClients = clients,
                    serverRunning = state == "RUNNING",
                    onPortChange = { text ->
                        portText = text.filter { it.isDigit() }.take(5)
                        portText.toIntOrNull()?.takeIf { it in 1024..65535 }?.let {
                            prefs(context).edit().putInt(KEY_PORT, it).apply()
                        }
                    },
                )
                NexTab.SETTINGS -> SettingsTab(device = device, diag = diag, logs = logs, versionName = versionName)
            }
        }
    }
    }
}
