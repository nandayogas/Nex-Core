package com.nex.vps

import android.Manifest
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
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

// Alamat bind untuk tahap ini: hanya loopback (sesuai PRD, tidak terbuka ke LAN).
private const val BIND_ADDR = "127.0.0.1:8080"
private const val REQ_NOTIF = 100

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Database log harus di folder aplikasi yang pasti bisa ditulis.
        if (NativeBridge.isLoaded) {
            NativeBridge.nativeInit(File(filesDir, "nex.db").absolutePath)
        }
        ServerService.ensureChannel(this)
        askPermissionsAutomatically()
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    ServerScreen()
                }
            }
        }
    }

    private val notifPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {
            // Lanjut ke izin baterai setelah jawaban notifikasi, apa pun jawabannya.
            askBatteryExemption()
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
    var state by remember { mutableStateOf("TIDAK DIKETAHUI") }
    var lastError by remember { mutableStateOf<String?>(null) }
    var logs by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var device by remember { mutableStateOf<DeviceInfo?>(null) }
    var diag by remember { mutableStateOf<Diagnostics?>(null) }

    fun refresh() {
        if (!NativeBridge.isLoaded) {
            state = "LIBRARY TIDAK DIMUAT"
            message = NativeBridge.error ?: ""
            return
        }
        val status = JSONObject(NativeBridge.nativeStatus())
        state = status.optString("state")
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
            diag = DiagnosticsCollector.collect(context)
            if (tick % 3 == 0) {
                device = DeviceDetector.collect(context)
            }
            tick++
            delay(2000)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("NEX VPS", style = MaterialTheme.typography.headlineMedium)
        Text("Status: $state", style = MaterialTheme.typography.titleMedium)
        Text("Alamat: $BIND_ADDR", style = MaterialTheme.typography.bodyMedium)

        lastError?.let {
            Text("Error terakhir: $it", color = MaterialTheme.colorScheme.error)
        }
        if (message.isNotEmpty()) {
            Text(message, color = MaterialTheme.colorScheme.error)
        }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = {
                message = ""
                ServerService.start(context, BIND_ADDR)
            }) {
                Text("Start")
            }
            Button(onClick = {
                message = ""
                ServerService.stop(context)
            }) {
                Text("Stop")
            }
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
