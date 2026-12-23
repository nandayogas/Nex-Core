package com.nex.vps

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Switch
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private class SecurityData(
    val sessions: List<JSONObject>,
    val clients: List<JSONObject>,
    val shares: List<JSONObject>,
    val devices: List<JSONObject>,
    val approvalRequired: Boolean
)

private fun secCall(base: String, token: String, method: String, path: String, body: JSONObject? = null): JSONObject {
    val c = FileApi.conn(Net.url(base, path), method, token)
    try {
        if (method == "POST") {
            c.doOutput = true
            if (body != null) c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body?.toString()?.toByteArray() ?: ByteArray(0)) }
        }
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText())
    } finally {
        c.disconnect()
    }
}

private fun listOf(json: JSONObject, name: String): List<JSONObject> {
    val arr = json.getJSONArray(name)
    return (0 until arr.length()).map { arr.getJSONObject(it) }
}

private fun time(ms: Long): String = DateFormat.getDateTimeInstance().format(Date(ms))

private fun deviceStatusLabel(status: String): String = when (status) {
    "pending" -> "Menunggu persetujuan"
    "approved" -> "Disetujui"
    "revoked" -> "Dicabut"
    else -> status
}

/** Sesi login, koneksi aktif, dan link bagikan. Semua data dari server. */
@Composable
fun SecurityScreen(base: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var data by remember { mutableStateOf<SecurityData?>(null) }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    BackHandler { onBack() }

    /** Menjalankan aksi (jika ada) lalu memuat ulang semua data. */
    fun load(t: String, action: (() -> Unit)? = null) {
        scope.launch {
            busy = true
            message = ""
            try {
                data = withContext(Dispatchers.IO) {
                    action?.invoke()
                    val devicesJson = secCall(base, t, "GET", "/api/devices")
                    SecurityData(
                        listOf(secCall(base, t, "GET", "/api/sessions"), "sessions"),
                        listOf(secCall(base, t, "GET", "/api/clients"), "clients"),
                        listOf(secCall(base, t, "GET", "/api/shares"), "shares"),
                        listOf(devicesJson, "devices"),
                        devicesJson.optBoolean("approval_required", true)
                    )
                }
            } catch (e: ApiException) {
                if (e.code == 401) {
                    token = null
                    data = null
                }
                message = e.message ?: "Gagal"
            } catch (e: Exception) {
                message = e.message ?: "Server tidak terjangkau."
            } finally {
                busy = false
            }
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        TextButton(onClick = onBack) { Text("Kembali") }
        SecurityOverview(loggedIn = token != null, approvalRequired = data?.approvalRequired, httpsOn = Net.https)
        if (message.isNotEmpty()) Text(message, color = NexColors.Danger)

        HttpsSection()

        val current = token
        if (current == null) {
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password admin") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth()
            )
            Button(enabled = !busy && password.isNotEmpty(), onClick = {
                scope.launch {
                    busy = true
                    message = ""
                    try {
                        val t = withContext(Dispatchers.IO) { FileApi.login(base, password) }
                        token = t
                        password = ""
                        load(t)
                    } catch (e: Exception) {
                        message = e.message ?: "Gagal masuk."
                        busy = false
                    }
                }
            }) { Text("Masuk") }
        } else {

        TextButton(enabled = !busy, onClick = { load(current) }) { Text("Muat ulang") }
        data?.let { d ->

        Text("Perangkat", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Wajibkan persetujuan", color = NexColors.TextPrimary, modifier = Modifier.weight(1f))
            Switch(checked = d.approvalRequired, enabled = !busy, onCheckedChange = { wanted ->
                load(current) { secCall(base, current, "POST", "/api/devices/policy", JSONObject().put("approval_required", wanted)) }
            })
        }
        Text(
            if (d.approvalRequired) "Perangkat lain di Wi-Fi harus disetujui di sini sebelum bisa login."
            else "Perangkat baru di Wi-Fi bisa langsung login. Perangkat yang dicabut tetap diblokir.",
            color = NexColors.TextSecondary
        )
        if (d.devices.isEmpty()) Text("Belum ada perangkat yang mencoba login.", color = NexColors.TextSecondary)
        d.devices.forEach { dev ->
            val id = dev.getLong("id")
            val status = dev.getString("status")
            NexCard {
                Text(dev.getString("name"), color = NexColors.TextPrimary)
                Text("${deviceStatusLabel(status)} · ${dev.getString("last_ip")}", color = NexColors.TextSecondary)
                Text("Terakhir: ${time(dev.getLong("last_seen_ms"))}", color = NexColors.TextSecondary)
                if (status != "approved") {
                    TextButton(enabled = !busy, onClick = {
                        load(current) { secCall(base, current, "POST", "/api/devices/approve", JSONObject().put("id", id)) }
                    }) { Text("Setujui", color = NexColors.Online) }
                }
                if (status != "revoked") {
                    TextButton(enabled = !busy, onClick = {
                        load(current) { secCall(base, current, "POST", "/api/devices/revoke", JSONObject().put("id", id)) }
                    }) { Text(if (status == "pending") "Tolak" else "Cabut", color = NexColors.Danger) }
                }
            }
        }

        Text("Sesi login", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        d.sessions.forEach { s ->
            val id = s.getString("id")
            NexCard {
                Text(if (s.getBoolean("current")) "$id (sesi ini)" else id, color = NexColors.TextPrimary)
                Text("Berakhir: ${time(s.getLong("expires_ms"))}", color = NexColors.TextSecondary)
                TextButton(enabled = !busy, onClick = {
                    load(current) { secCall(base, current, "POST", "/api/sessions/revoke", JSONObject().put("id", id)) }
                }) { Text("Cabut", color = NexColors.Danger) }
            }
        }
        TextButton(enabled = !busy, onClick = {
            load(current) { secCall(base, current, "POST", "/api/sessions/revoke-others") }
        }) { Text("Cabut semua sesi lain", color = NexColors.Danger) }

        Text("Koneksi aktif (5 menit)", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        d.clients.forEach { c ->
            NexCard {
                Text(c.getString("ip"), color = NexColors.TextPrimary)
                Text("${c.getInt("requests")} request, terakhir ${time(c.getLong("last_seen_ms"))}", color = NexColors.TextSecondary)
            }
        }

        Text("Link bagikan", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        if (d.shares.isEmpty()) Text("Tidak ada link aktif.", color = NexColors.TextSecondary)
        d.shares.forEach { s ->
            val id = s.getLong("id")
            NexCard {
                Text(s.getString("path"), color = NexColors.TextPrimary)
                Text("Sisa ${s.getLong("expires_in_secs") / 3600} jam", color = NexColors.TextSecondary)
                TextButton(enabled = !busy, onClick = {
                    load(current) { secCall(base, current, "POST", "/api/shares/revoke?id=$id") }
                }) { Text("Cabut", color = NexColors.Danger) }
            }
        }
        }
        }
    }
}

/** Saklar HTTPS dan sidik jari sertifikat untuk dicocokkan di perangkat lain. */
@Composable
private fun HttpsSection() {
    val context = LocalContext.current
    var wanted by remember { mutableStateOf(Net.wantsHttps(context)) }
    NexCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("HTTPS (sertifikat sendiri)", color = NexColors.TextPrimary, modifier = Modifier.weight(1f))
            Switch(checked = wanted, onCheckedChange = {
                wanted = it
                Net.setWantsHttps(context, it)
            })
        }
        Text(
            if (wanted != Net.https) "Restart server agar perubahan berlaku."
            else if (wanted) "Browser akan memberi peringatan. Cocokkan sidik jari SHA-256 sebelum melanjutkan."
            else "Koneksi belum dienkripsi.",
            color = NexColors.TextSecondary
        )
        Net.fingerprint()?.let { Text(it, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall) }
    }
}

/** Kartu ringkasan keamanan. Setiap baris dihitung dari data nyata: sesi, persetujuan perangkat, dan HTTPS. */
@Composable
private fun SecurityOverview(loggedIn: Boolean, approvalRequired: Boolean?, httpsOn: Boolean) {
    val approvalOn = approvalRequired == true
    val allGood = loggedIn && approvalOn && httpsOn
    val title = when {
        !loggedIn -> "Masuk untuk memeriksa"
        allGood -> "Keamanan Baik"
        else -> "Perlu Perhatian"
    }
    val tint = if (allGood) NexColors.Online else NexColors.Folder
    NexCard(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            NexIconView(NexIcon.SHIELD, tint, Modifier.size(56.dp))
            Text(title, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleLarge)
            Text(
                "Dihitung dari pengaturan server saat ini.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall
            )
        }
        SecurityCheck("Login Protection", "Aktif", NexColors.Online)
        SecurityCheck(
            "Access Control",
            when (approvalRequired) {
                null -> "Belum diketahui"
                true -> "Aktif"
                false -> "Nonaktif"
            },
            if (approvalOn) NexColors.Online else NexColors.Folder
        )
        SecurityCheck(
            "Enkripsi Data",
            if (httpsOn) "Aktif" else "Nonaktif (HTTP)",
            if (httpsOn) NexColors.Online else NexColors.Folder
        )
    }
}

@Composable
private fun SecurityCheck(label: String, value: String, color: androidx.compose.ui.graphics.Color) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Text(label, color = NexColors.TextPrimary, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Text(value, color = color, style = MaterialTheme.typography.labelLarge)
    }
}
