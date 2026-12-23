package com.nex.vps

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.net.ConnectException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Klien untuk REST tester. Dipanggil dari thread IO saja. */
object DevApi {
    data class Result(val code: Int, val body: String, val ms: Long)

    fun send(base: String, token: String, method: String, path: String, body: String?): Result {
        val start = System.currentTimeMillis()
        val c = FileApi.conn(Net.url(base, path), method, token)
        try {
            if (body != null) {
                c.doOutput = true
                c.setRequestProperty("Content-Type", "application/json")
                c.outputStream.use { it.write(body.toByteArray()) }
            }
            val code = c.responseCode
            val stream = if (code in 200..299) c.inputStream else c.errorStream
            val text = stream?.bufferedReader()?.readText().orEmpty()
            return Result(code, text, System.currentTimeMillis() - start)
        } finally {
            c.disconnect()
        }
    }

    /** Rapikan JSON agar mudah dibaca. Teks lain ditampilkan apa adanya. */
    fun pretty(s: String): String = try {
        JSONObject(s).toString(2)
    } catch (e: Exception) {
        try {
            JSONArray(s).toString(2)
        } catch (e2: Exception) {
            s
        }
    }
}

/** Endpoint yang sering dipakai. Tombol cepat hanya mengisi path, tidak mengirim apa pun. */
private val QUICK_PATHS = listOf(
    "/api/health",
    "/api/status",
    "/api/logs",
    "/api/storage",
    "/api/services",
    "/api/sites",
    "/api/sites/logs",
    "/api/requests",
    "/api/docs",
    "/api/tokens",
    "/api/db",
    "/api/clients",
    "/api/sessions",
)

@Composable
fun DevToolsScreen(base: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var method by remember { mutableStateOf("GET") }
    var path by remember { mutableStateOf("/api/health") }
    var body by remember { mutableStateOf("{}") }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var result by remember { mutableStateOf<DevApi.Result?>(null) }

    // Semua request jaringan jalan di thread IO; hasil dan error dikembalikan ke UI.
    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = null
            try {
                val res = withContext(Dispatchers.IO) { work() }
                onOk(res)
            } catch (e: ApiException) {
                if (e.code == 401) {
                    token = null
                    message = "Sesi habis. Masuk lagi."
                } else {
                    message = e.message
                }
            } catch (e: ConnectException) {
                message = "Server belum berjalan. Tekan Start dulu."
            } catch (e: Exception) {
                message = e.message ?: "Terjadi kesalahan."
            } finally {
                busy = false
            }
        }
    }

    fun send() {
        val t = token ?: return
        if (!path.startsWith("/") || path.contains("://")) {
            message = "Path harus diawali / dan tidak boleh berisi alamat lengkap."
            return
        }
        val payload = if (method == "POST") body else null
        call({ DevApi.send(base, t, method, path, payload) }) { result = it }
    }

    BackHandler { onBack() }

    val current = token
    if (current == null) {
        Column(
            modifier = Modifier.fillMaxSize().padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text("Developer Tools", style = MaterialTheme.typography.headlineMedium)
            Text(
                "Masuk dengan password admin untuk mencoba endpoint.",
                style = MaterialTheme.typography.bodyMedium,
                color = NexColors.TextSecondary
            )
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password admin") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth()
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    enabled = !busy && password.isNotEmpty(),
                    onClick = {
                        call({ FileApi.login(base, password) }) {
                            token = it
                            password = ""
                        }
                    }
                ) { Text("Masuk") }
                TextButton(onClick = onBack) { Text("Kembali") }
            }
            message?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text("Developer Tools", style = MaterialTheme.typography.headlineMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            TextButton(onClick = onBack) { Text("Kembali") }
        }

        Text("Endpoint cepat", style = MaterialTheme.typography.titleMedium)
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            QUICK_PATHS.forEach { p ->
                OutlinedButton(onClick = {
                    path = p
                    method = "GET"
                }) { Text(p, style = MaterialTheme.typography.labelSmall) }
            }
        }

        Text("Permintaan", style = MaterialTheme.typography.titleMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("GET", "POST").forEach { m ->
                if (m == method) {
                    Button(onClick = { method = m }) { Text(m) }
                } else {
                    OutlinedButton(onClick = { method = m }) { Text(m) }
                }
            }
        }
        OutlinedTextField(
            value = path,
            onValueChange = { path = it },
            label = { Text("Path, contoh /api/services") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )
        if (method == "POST") {
            OutlinedTextField(
                value = body,
                onValueChange = { body = it },
                label = { Text("Body JSON") },
                minLines = 3,
                modifier = Modifier.fillMaxWidth(),
                textStyle = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace)
            )
            Text(
                "Hati-hati: POST bisa mengubah data, misalnya /api/sites/delete.",
                style = MaterialTheme.typography.bodySmall,
                color = NexColors.Danger
            )
        }
        Button(enabled = !busy, onClick = { send() }) { Text("Kirim") }

        if (busy) {
            Text("Memproses...", style = MaterialTheme.typography.bodySmall, color = NexColors.TextSecondary)
        }
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }

        result?.let { r ->
            Text(
                "HTTP ${r.code} - ${r.ms} ms",
                style = MaterialTheme.typography.labelLarge,
                color = if (r.code in 200..299) NexColors.Online else NexColors.Danger
            )
            Text(
                DevApi.pretty(r.body).ifEmpty { "(body kosong)" },
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .padding(10.dp)
            )
        }
    }
}
