package com.nex.vps

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.clickable
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.net.ConnectException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class ServiceItem(
    val id: String,
    val label: String,
    val enabled: Boolean,
    val running: Boolean,
    val toggleable: Boolean,
    val detail: String,
)

/**
 * Klien API layanan. Memakai koneksi dan penanganan error yang sama dengan FileApi.
 * Dipanggil dari thread IO saja.
 */
object ServiceApi {
    fun list(base: String, token: String): List<ServiceItem> {
        val c = FileApi.conn(Net.url(base, "/api/services"), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("services")
            return (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                ServiceItem(
                    id = o.getString("id"),
                    label = o.getString("label"),
                    enabled = o.getBoolean("enabled"),
                    running = o.getBoolean("running"),
                    toggleable = o.getBoolean("toggleable"),
                    detail = o.getString("detail"),
                )
            }
        } finally {
            c.disconnect()
        }
    }

    fun toggle(base: String, token: String, id: String, enabled: Boolean) {
        val c = FileApi.conn(Net.url(base, "/api/services/toggle"), "POST", token)
        try {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use {
                it.write(JSONObject().put("id", id).put("enabled", enabled).toString().toByteArray())
            }
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        } finally {
            c.disconnect()
        }
    }
}

/** Satu baris layanan: nama, keterangan, status, dan switch jika layanan itu boleh dimatikan. */
@Composable
private fun ServiceRow(item: ServiceItem, busy: Boolean, onToggle: (Boolean) -> Unit) {
    val (statusText, statusColor) = when {
        !item.enabled -> "Nonaktif" to NexColors.Danger
        item.running -> "Running" to NexColors.Online
        else -> "Stopped" to NexColors.TextSecondary
    }
    val icon = when {
        item.id.contains("file") -> NexIcon.FOLDER
        item.id.contains("api") -> NexIcon.CODE
        item.id.contains("db") || item.id.contains("data") -> NexIcon.SETTINGS
        item.id.contains("web") || item.id.contains("site") -> NexIcon.NETWORK
        else -> NexIcon.TOOLS
    }
    NexCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBubble(icon, NexColors.Primary)
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(item.label, style = MaterialTheme.typography.titleMedium, color = NexColors.TextPrimary)
                Text(statusText, style = MaterialTheme.typography.labelMedium, color = statusColor)
                Text(item.detail, style = MaterialTheme.typography.bodySmall, color = NexColors.TextSecondary)
            }
            if (item.toggleable) {
                Switch(checked = item.enabled, enabled = !busy, onCheckedChange = onToggle)
            } else {
                Text("Selalu aktif", style = MaterialTheme.typography.labelSmall, color = NexColors.TextSecondary)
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

    // Muat ulang daftar saat masuk, lalu tiap 3 detik agar status RUNNING/STOPPED tetap segar.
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
                "Masuk dengan password admin untuk mengatur layanan.",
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
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        NexAppBar(title = "App Manager", leading = NexIcon.BACK, onLeading = onBack)
        Text(
            "Mematikan layanan langsung berlaku. Web Server dan Database selalu aktif.",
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
                    onToggle = { enabled ->
                        call({ ServiceApi.toggle(base, current, item.id, enabled) }) {
                            reloadKey += 1
                        }
                    }
                )
            }
        }
        OutlinedButton(
            onClick = { reloadKey += 1 },
            enabled = !busy,
            modifier = Modifier.fillMaxWidth()
        ) { Text("Muat ulang layanan") }
    }
}
