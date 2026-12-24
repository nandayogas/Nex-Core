package com.nex.vps

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.net.ConnectException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Satu baris layanan. `health` berasal dari /api/dashboard/health, null jika belum dimuat. */
data class ServiceRow(
    val id: String,
    val label: String,
    val detail: String,
    val enabled: Boolean,
    val running: Boolean,
    val toggleable: Boolean,
    val health: String?,
)

/** Pemanggil API layanan. Semua pemanggilan memakai token sesi admin, sama seperti layar lain. */
object ServicesApi {
    fun list(base: String, token: String): List<ServiceRow> {
        val services = getJson(base, token, "/api/services").getJSONArray("services")
        val health = getJson(base, token, "/api/dashboard/health").getJSONArray("services")
        val healthById = HashMap<String, String>()
        for (i in 0 until health.length()) {
            val o = health.getJSONObject(i)
            healthById[o.getString("id")] = o.getString("status")
        }
        return (0 until services.length()).map { i ->
            val o = services.getJSONObject(i)
            val id = o.getString("id")
            ServiceRow(
                id = id,
                label = o.getString("label"),
                detail = o.optString("detail"),
                enabled = o.getBoolean("enabled"),
                running = o.getBoolean("running"),
                toggleable = o.getBoolean("toggleable"),
                health = healthById[id],
            )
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

    private fun getJson(base: String, token: String, path: String): JSONObject {
        val c = FileApi.conn(Net.url(base, path), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            return JSONObject(c.inputStream.bufferedReader().readText())
        } finally {
            c.disconnect()
        }
    }
}

/**
 * Panel layanan server. Data hanya diambil saat server berjalan dan setelah admin masuk.
 * Token disimpan di memori layar ini, tidak di disk. Tombol nyala atau mati hanya muncul
 * untuk layanan yang memang bisa dimatikan menurut backend.
 */
@Composable
fun ServicesPanel(base: String, serverRunning: Boolean) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var rows by remember { mutableStateOf<List<ServiceRow>>(emptyList()) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }

    // Semua request jalan di thread IO. Error ditampilkan di panel, tidak dibiarkan crash.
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
                message = "Server belum berjalan."
            } catch (e: Exception) {
                message = e.message ?: "Terjadi kesalahan."
            } finally {
                busy = false
            }
        }
    }

    // Muat ulang tiap 5 detik selama panel terbuka, server berjalan, dan sesi masih aktif.
    LaunchedEffect(token, serverRunning) {
        val t = token ?: return@LaunchedEffect
        if (!serverRunning) return@LaunchedEffect
        while (true) {
            try {
                rows = withContext(Dispatchers.IO) { ServicesApi.list(base, t) }
                message = null
            } catch (e: ApiException) {
                if (e.code == 401) {
                    token = null
                    message = "Sesi habis. Masuk lagi."
                    return@LaunchedEffect
                }
                message = e.message
            } catch (e: Exception) {
                message = e.message ?: "Gagal memuat layanan."
            }
            delay(5_000)
        }
    }

    NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Layanan server",
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleMedium,
        )

        val current = token
        when {
            !serverRunning -> Text(
                "Server belum berjalan. Tekan Start untuk melihat layanan.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
            current == null -> {
                Text(
                    "Masuk dengan password admin untuk melihat dan mengatur layanan.",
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
                    onClick = {
                        val pw = password
                        call({ FileApi.login(base, pw) }) { newToken ->
                            token = newToken
                            password = ""
                        }
                    },
                    enabled = !busy && password.isNotBlank(),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = NexColors.Primary,
                        contentColor = NexColors.TextPrimary,
                    ),
                ) { Text("Masuk") }
            }
            else -> {
                if (rows.isEmpty() && !busy) {
                    Text(
                        "Memuat layanan...",
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                rows.forEach { row ->
                    ServiceLine(
                        row = row,
                        busy = busy,
                        onToggle = {
                            call({
                                ServicesApi.toggle(base, current, row.id, !row.enabled)
                                ServicesApi.list(base, current)
                            }) { rows = it }
                        },
                    )
                }
                TextButton(
                    onClick = { call({ ServicesApi.list(base, current) }) { rows = it } },
                    enabled = !busy,
                ) { Text("Muat ulang", color = NexColors.PrimaryLight) }
            }
        }

        message?.let {
            Text(it, color = NexColors.Danger, style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun ServiceLine(row: ServiceRow, busy: Boolean, onToggle: () -> Unit) {
    val (healthText, healthColor) = when (row.health) {
        "ok" -> "Sehat" to NexColors.Online
        "down" -> "Bermasalah" to NexColors.Danger
        "stopped" -> "Dimatikan" to NexColors.TextSecondary
        else -> "Belum diperiksa" to NexColors.TextSecondary
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(NexColors.SurfaceRow)
            .padding(10.dp),
    ) {
        Box(
            modifier = Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(healthColor),
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(row.label, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleSmall)
            Text(
                listOf(healthText, row.detail).filter { it.isNotBlank() }.joinToString(" · "),
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        if (row.toggleable) {
            TextButton(onClick = onToggle, enabled = !busy) {
                Text(
                    if (row.enabled) "Matikan" else "Nyalakan",
                    color = if (row.enabled) NexColors.Danger else NexColors.Online,
                )
            }
        }
    }
}
