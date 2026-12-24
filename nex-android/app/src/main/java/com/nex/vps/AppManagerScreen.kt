package com.nex.vps

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.activity.compose.BackHandler
import com.nex.vps.ui.theme.NexColors
import java.net.ConnectException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * Satu aplikasi dari `/api/apps`. [status] berasal dari pemeriksaan nyata di server:
 * "running", "stopped", "down", atau "uninstalled".
 */
data class ServiceItem(
    val id: String,
    val label: String,
    val toggleable: Boolean,
    val installed: Boolean,
    val enabled: Boolean,
    val status: String,
    val detail: String,
)

/**
 * Klien API aplikasi. Memakai koneksi dan penanganan error yang sama dengan FileApi.
 * Dipanggil dari thread IO saja.
 */
object ServiceApi {
    private fun parse(o: JSONObject) = ServiceItem(
        id = o.getString("id"),
        label = o.getString("label"),
        toggleable = o.getBoolean("toggleable"),
        installed = o.getBoolean("installed"),
        enabled = o.getBoolean("enabled"),
        status = o.getString("status"),
        detail = o.getString("detail"),
    )

    fun list(base: String, token: String): List<ServiceItem> {
        val c = FileApi.conn(Net.url(base, "/api/apps"), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("apps")
            return (0 until arr.length()).map { i -> parse(arr.getJSONObject(i)) }
        } finally {
            c.disconnect()
        }
    }

    /** `action` salah satu dari: install, uninstall, start, stop, restart. */
    fun action(base: String, token: String, id: String, action: String): ServiceItem {
        val c = FileApi.conn(Net.url(base, "/api/apps/$action"), "POST", token)
        try {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use {
                it.write(JSONObject().put("id", id).toString().toByteArray())
            }
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            return parse(JSONObject(c.inputStream.bufferedReader().readText()))
        } finally {
            c.disconnect()
        }
    }
}

/** Satu baris aplikasi: nama, status, dan tombol sesuai keadaannya. */
@Composable
private fun ServiceRow(
    item: ServiceItem,
    busy: Boolean,
    onAction: (String) -> Unit,
    onUninstallRequest: () -> Unit,
) {
    val (statusText, statusColor) = when (item.status) {
        "running" -> "Running" to NexColors.Online
        "stopped" -> "Stopped" to NexColors.TextSecondary
        "down" -> "Gagal diperiksa" to NexColors.Danger
        "uninstalled" -> "Belum dipasang" to NexColors.TextSecondary
        else -> item.status to NexColors.TextSecondary
    }
    NexCard {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(item.label, style = MaterialTheme.typography.titleMedium, color = NexColors.TextPrimary)
                    Text(statusText, style = MaterialTheme.typography.labelMedium, color = statusColor)
                    Text(item.detail, style = MaterialTheme.typography.bodySmall, color = NexColors.TextSecondary)
                }
                if (item.toggleable && item.installed) {
                    Switch(
                        checked = item.enabled,
                        enabled = !busy,
                        onCheckedChange = { onAction(if (it) "start" else "stop") }
                    )
                }
            }
            if (!item.toggleable) {
                Text("Selalu aktif", style = MaterialTheme.typography.labelSmall, color = NexColors.TextSecondary)
            } else if (!item.installed) {
                Button(enabled = !busy, onClick = { onAction("install") }) { Text("Pasang") }
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(enabled = !busy && item.enabled, onClick = { onAction("restart") }) {
                        Text("Restart")
                    }
                    TextButton(enabled = !busy, onClick = onUninstallRequest) { Text("Lepas") }
                }
            }
        }
    }
}

@Composable
fun AppManagerScreen(base: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var services by remember { mutableStateOf<List<ServiceItem>>(emptyList()) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableStateOf(0) }
    var pendingUninstall by remember { mutableStateOf<ServiceItem?>(null) }

    // Semua request jaringan jalan di thread IO; hasil dan error dikembalikan ke UI.
    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = null
            try {
                val result = withContext(Dispatchers.IO) { work() }
                onOk(result)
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

    // Muat ulang daftar saat masuk, lalu tiap 3 detik agar status tetap segar.
    LaunchedEffect(token, reloadKey) {
        val t = token ?: return@LaunchedEffect
        call({ ServiceApi.list(base, t) }) { services = it }
    }
    LaunchedEffect(token) {
        while (token != null) {
            delay(3000)
            reloadKey += 1
        }
    }

    BackHandler { onBack() }

    val current = token
    if (current == null) {
        Column(
            modifier = Modifier.fillMaxSize().padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text("App Manager", style = MaterialTheme.typography.headlineMedium)
            Text(
                "Masuk dengan password admin untuk mengatur aplikasi.",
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

    fun runAction(item: ServiceItem, action: String) {
        call({ ServiceApi.action(base, current, item.id, action) }) {
            reloadKey += 1
        }
    }

    pendingUninstall?.let { item ->
        AlertDialog(
            onDismissRequest = { pendingUninstall = null },
            title = { Text("Lepas ${item.label}?") },
            text = {
                Text("Aplikasi dinonaktifkan dan dilepas dari daftar aktif. File di penyimpanan tidak dihapus.")
            },
            confirmButton = {
                TextButton(onClick = {
                    pendingUninstall = null
                    runAction(item, "uninstall")
                }) { Text("Lepas") }
            },
            dismissButton = {
                TextButton(onClick = { pendingUninstall = null }) { Text("Batal") }
            }
        )
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        NexAppBar(title = "App Manager", leading = NexIcon.BACK, onLeading = onBack)
        Text(
            "Status berasal dari pemeriksaan server. Web Server dan Database selalu aktif.",
            style = MaterialTheme.typography.bodySmall,
            color = NexColors.TextSecondary
        )
        if (busy) {
            Text("Memproses...", style = MaterialTheme.typography.bodySmall, color = NexColors.TextSecondary)
        }
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }

        LazyColumn(
            modifier = Modifier.fillMaxWidth().weight(1f),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            items(services, key = { it.id }) { item ->
                ServiceRow(
                    item = item,
                    busy = busy,
                    onAction = { action -> runAction(item, action) },
                    onUninstallRequest = { pendingUninstall = item },
                )
            }
        }
        OutlinedButton(
            onClick = { reloadKey += 1 },
            enabled = !busy,
            modifier = Modifier.fillMaxWidth()
        ) { Text("Muat ulang aplikasi") }
    }
}
