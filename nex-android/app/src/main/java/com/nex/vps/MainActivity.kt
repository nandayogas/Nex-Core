package com.nex.vps

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// Alamat bind untuk tahap ini: hanya loopback (sesuai PRD, tidak terbuka ke LAN).
private const val BIND_ADDR = "127.0.0.1:8080"

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Database log harus di folder aplikasi yang pasti bisa ditulis.
        if (NativeBridge.isLoaded) {
            NativeBridge.nativeInit(File(filesDir, "nex.db").absolutePath)
        }
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    ServerScreen()
                }
            }
        }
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
    val scope = rememberCoroutineScope()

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

    fun runNative(failText: String, action: () -> Boolean) {
        scope.launch {
            val ok = withContext(Dispatchers.IO) {
                if (NativeBridge.isLoaded) action() else false
            }
            message = if (ok) "" else failText
            refresh()
        }
    }

    // Segarkan status dan log setiap 2 detik, dan data perangkat setiap 5 detik.
    LaunchedEffect(Unit) {
        var tick = 0
        while (true) {
            refresh()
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
                runNative("Gagal start server. Lihat log.") { NativeBridge.nativeStart(BIND_ADDR) }
            }) {
                Text("Start")
            }
            Button(onClick = {
                runNative("Gagal stop server. Lihat log.") { NativeBridge.nativeStop() }
            }) {
                Text("Stop")
            }
        }

        DeviceSection(device)

        Text("Log", style = MaterialTheme.typography.titleMedium)
        Text(
            text = logs.ifEmpty { "(belum ada log)" },
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.fillMaxWidth()
        )
    }
}
