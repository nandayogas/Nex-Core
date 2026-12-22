package com.nex.vps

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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import com.nex.vps.ui.theme.NexTheme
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
import java.io.File
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

// Hanya loopback secara default. Akses LAN harus dinyalakan manual lewat switch.
private const val BIND_ADDR = "127.0.0.1:8080"
private const val LAN_PORT = 8080
private const val KEY_LAN = "lan_enabled"
private const val REQ_NOTIF = 100

private fun prefs(ctx: Context) = ctx.getSharedPreferences("nex_prefs", Context.MODE_PRIVATE)

class MainActivity : ComponentActivity() {
    private val notifPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {
            // Lanjut ke izin baterai setelah jawaban notifikasi, apa pun jawabannya.
            askBatteryExemption()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Database log harus di folder aplikasi yang pasti bisa ditulis.
        if (NativeBridge.isLoaded) {
            NativeBridge.nativeInit(File(filesDir, "nex.db").absolutePath)
        }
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
    var logs by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var device by remember { mutableStateOf<DeviceInfo?>(null) }
    var diag by remember { mutableStateOf<Diagnostics?>(null) }
    var lan by remember { mutableStateOf(prefs(context).getBoolean(KEY_LAN, false)) }
    var lanIp by remember { mutableStateOf<String?>(null) }
    var showFiles by remember { mutableStateOf(false) }
    var showSites by remember { mutableStateOf(false) }
    var showApps by remember { mutableStateOf(false) }
    var showDev by remember { mutableStateOf(false) }

    fun refresh() {
        if (!NativeBridge.isLoaded) {
            state = "LIBRARY TIDAK DIMUAT"
            message = NativeBridge.error ?: ""
            return
        }
        val status = JSONObject(NativeBridge.nativeStatus())
        state = status.optString("state")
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
            refresh()
            lanIp = LanAddress.wifiIpv4()
            diag = DiagnosticsCollector.collect(context)
            if (tick % 3 == 0) {
                device = DeviceDetector.collect(context)
            }
            tick++
            delay(2000)
        }
    }

    fun startServer() {
        message = ""
        val bind: String? = if (lan) {
            val ip = LanAddress.wifiIpv4()
            if (ip == null) {
                message = "Wi-Fi belum terhubung. Sambungkan Wi-Fi, atau matikan Akses LAN."
                null
            } else {
                "$ip:$LAN_PORT"
            }
        } else {
            BIND_ADDR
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

    if (showFiles) {
        FileManagerScreen(base = addr, onBack = { showFiles = false })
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

    if (showDev) {
        DevToolsScreen(base = addr, onBack = { showDev = false })
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("NEX VPS", style = MaterialTheme.typography.headlineMedium)

        DashboardScreen(
            serverState = state,
            address = if (state == "RUNNING") addr else null,
            lastError = lastError,
            device = device,
            onStart = { startServer() },
            onStop = { stopServer() },
            onRestart = { restartServer() },
        )

        if (message.isNotEmpty()) {
            Text(message, color = MaterialTheme.colorScheme.error)
        }

        Button(onClick = { showFiles = true }) {
            Text("File Manager")
        }

        Button(onClick = { showSites = true }) {
            Text("Web Hosting")
        }

        Button(onClick = { showApps = true }) {
            Text("App Manager")
        }

        Button(onClick = { showDev = true }) {
            Text("Developer Tools")
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text("Akses dari LAN (Wi-Fi)", style = MaterialTheme.typography.bodyMedium)
            Switch(
                checked = lan,
                onCheckedChange = {
                    lan = it
                    prefs(context).edit().putBoolean(KEY_LAN, it).apply()
                }
            )
        }
        if (lan) {
            Text(
                "Alamat LAN: http://${lanIp ?: "Wi-Fi belum terhubung"}:$LAN_PORT",
                style = MaterialTheme.typography.bodyMedium
            )
            Text(
                "Hanya untuk Wi-Fi rumah. Koneksi belum terenkripsi (HTTP). " +
                    "Berlaku saat Start berikutnya.",
                style = MaterialTheme.typography.bodySmall
            )
        }

        DeviceSection(device)
        DiagnosticsSection(diag)

        Text("Log", style = MaterialTheme.typography.titleMedium)
        Text(
            text = logs.ifEmpty { "(belum ada log)" },
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.fillMaxWidth()
        )
    }
}
