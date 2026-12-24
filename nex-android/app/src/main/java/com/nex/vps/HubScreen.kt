package com.nex.vps

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.net.URLEncoder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private data class HubNode(val id: Long, val name: String, val url: String)
private data class Found(val name: String, val url: String)
private data class Traffic(val hourMs: Long, val ip: String, val requests: Long)

private fun history(base: String, token: String): List<Traffic> {
    val array = localCall(base, token, "GET", "/api/network/history?limit=50").getJSONArray("buckets")
    return (0 until array.length()).map {
        val o = array.getJSONObject(it)
        Traffic(o.getLong("hour_ms"), o.getString("ip"), o.getLong("requests"))
    }
}

/** Panggilan ke server di HP ini (daftar node dan kode pairing). */
private fun localCall(base: String, token: String, method: String, path: String): JSONObject {
    val c = FileApi.conn(Net.url(base, path), method, token)
    try {
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText())
    } finally {
        c.disconnect()
    }
}

private fun listNodes(base: String, token: String): List<HubNode> {
    val array = localCall(base, token, "GET", "/api/hub/nodes").getJSONArray("nodes")
    return (0 until array.length()).map {
        val o = array.getJSONObject(it)
        HubNode(o.getLong("id"), o.getString("name"), o.getString("base_url"))
    }
}

private fun summary(status: JSONObject): String {
    val res = status.optJSONObject("resources")
    val power = status.optJSONObject("power")
    val parts = mutableListOf(status.optString("state"))
    status.optLong("uptime_secs", -1).takeIf { it >= 0 }?.let { parts += "uptime ${it / 3600}j ${it % 3600 / 60}m" }
    if (res != null && !res.isNull("ram_available_mb")) parts += "RAM bebas ${res.optLong("ram_available_mb")} MB"
    if (power != null && !power.isNull("battery_percent")) parts += "baterai ${power.optInt("battery_percent")}%"
    if (power != null && !power.isNull("temp_c")) parts += "%.0f°C".format(power.optDouble("temp_c"))
    return parts.joinToString(" · ")
}

/** Mencari NEX lain di Wi-Fi lewat mDNS `_nex._tcp` selama layar terbuka. */
@Composable
private fun discoverNex(): List<Found> {
    val context = LocalContext.current
    val found = remember { mutableStateListOf<Found>() }
    DisposableEffect(Unit) {
        val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        // NsdManager hanya bisa resolve satu layanan dalam satu waktu, jadi diantrekan.
        val queue = ArrayDeque<NsdServiceInfo>()
        var resolving = false
        var closed = false
        fun next() {
            if (resolving || closed) return
            val item = queue.removeFirstOrNull() ?: return
            resolving = true
            nsd.resolveService(item, object : NsdManager.ResolveListener {
                override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                    main.post { resolving = false; next() }
                }
                override fun onServiceResolved(info: NsdServiceInfo) {
                    main.post {
                        val host = info.host?.hostAddress
                        val own = LanAddress.wifiIpv4()
                        if (host != null && host != own && !host.contains(':')) {
                            val scheme = info.attributes["scheme"]?.let { String(it) } ?: "http"
                            val entry = Found(info.serviceName, "$scheme://$host:${info.port}")
                            if (found.none { it.url == entry.url }) found.add(entry)
                        }
                        resolving = false
                        next()
                    }
                }
            })
        }
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(serviceType: String) {}
            override fun onDiscoveryStopped(serviceType: String) {}
            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {}
            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
            override fun onServiceFound(info: NsdServiceInfo) {
                main.post { queue.add(info); next() }
            }
            override fun onServiceLost(info: NsdServiceInfo) {
                main.post { found.removeAll { it.name == info.serviceName } }
            }
        }
        val started = runCatching {
            nsd.discoverServices("_nex._tcp.", NsdManager.PROTOCOL_DNS_SD, listener)
        }.isSuccess
        onDispose {
            closed = true
            if (started) runCatching { nsd.stopServiceDiscovery(listener) }
        }
    }
    return found
}

@Composable
fun HubScreen(base: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var nodes by remember { mutableStateOf<List<HubNode>>(emptyList()) }
    val statuses = remember { mutableStateMapOf<String, String>() }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var myCode by remember { mutableStateOf<String?>(null) }
    var name by remember { mutableStateOf("") }
    var address by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var confirmFingerprint by remember { mutableStateOf<Pair<String, String>?>(null) }
    var traffic by remember { mutableStateOf<List<Traffic>>(emptyList()) }
    var deviceName by remember { mutableStateOf(Net.deviceName(context)) }
    val found = discoverNex()

    BackHandler { onBack() }

    fun run(work: suspend () -> Unit) {
        scope.launch {
            busy = true
            message = ""
            try {
                work()
            } catch (e: ApiException) {
                message = e.message ?: "Gagal"
            } catch (e: Exception) {
                message = e.message ?: "Tidak terjangkau."
            } finally {
                busy = false
            }
        }
    }

    suspend fun refreshStatuses(list: List<HubNode>) {
        list.forEach { node ->
            statuses[node.url] = withContext(Dispatchers.IO) {
                val secret = HubSecrets.load(context, node.url)
                if (secret == null) {
                    "Belum pairing di HP ini"
                } else {
                    runCatching { summary(HubClient.status(node.url, secret)) }
                        .getOrElse { "Tidak terjangkau: ${it.message}" }
                }
            }
        }
    }

    suspend fun reload(t: String) {
        val (list, recent) = withContext(Dispatchers.IO) { listNodes(base, t) to history(base, t) }
        nodes = list
        traffic = recent
        refreshStatuses(list)
    }

    /** Pairing lalu daftarkan node. Untuk HTTPS, [fingerprint] sudah dicocokkan pengguna. */
    fun pair(url: String, fingerprint: String?) {
        val t = token ?: return
        run {
            withContext(Dispatchers.IO) {
                val remote = HubClient.redeem(url, code, fingerprint)
                HubSecrets.save(context, url, HubSecret(remote, fingerprint))
                if (listNodes(base, t).none { it.url == url }) {
                    val q = "name=${URLEncoder.encode(name.trim(), "UTF-8")}&url=${URLEncoder.encode(url, "UTF-8")}"
                    localCall(base, t, "POST", "/api/hub/nodes?$q")
                }
            }
            name = ""
            address = ""
            code = ""
            reload(t)
        }
    }

    // Status diperbarui tiap 60 detik, dan berhenti saat mode hemat daya.
    LaunchedEffect(token) {
        while (token != null) {
            delay(60_000)
            if (!PowerPolicy.saverActive) refreshStatuses(nodes)
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        NexAppBar(title = "Device Hub", leading = NexIcon.BACK, onLeading = onBack)
        if (message.isNotEmpty()) Text(message, color = NexColors.Danger)

        val current = token
        if (current == null) {
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password admin") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth(),
            )
            Button(enabled = !busy && password.isNotEmpty(), onClick = {
                run {
                    val t = withContext(Dispatchers.IO) { FileApi.login(base, password) }
                    token = t
                    password = ""
                    reload(t)
                }
            }) { Text("Masuk") }
            return@Column
        }

        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            OutlinedTextField(
                deviceName,
                { deviceName = it.take(40) },
                label = { Text("Nama HP ini di jaringan") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            TextButton(onClick = {
                Net.setDeviceName(context, deviceName)
                deviceName = Net.deviceName(context)
            }) { Text("Simpan nama") }
            Text(
                "Terlihat oleh NEX lain saat Akses LAN aktif.",
                color = NexColors.TextSecondary,
                style = MaterialTheme.typography.bodySmall,
            )
        }

        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Kode pairing HP ini", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            Text(
                myCode ?: "Buat kode, lalu ketik di NEX yang ingin memantau HP ini.",
                color = if (myCode != null) NexColors.Accent else NexColors.TextSecondary,
                style = if (myCode != null) MaterialTheme.typography.headlineLarge else MaterialTheme.typography.bodySmall,
            )
            if (myCode != null) {
                Text("Berlaku 2 menit, sekali pakai.", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                Net.fingerprint()?.takeIf { Net.https }?.let {
                    Text("Sidik jari: $it", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                }
            }
            Button(enabled = !busy, onClick = {
                run {
                    myCode = withContext(Dispatchers.IO) { localCall(base, current, "POST", "/api/hub/pair") }.getString("code")
                }
            }) { Text("Buat kode") }
        }

        NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Tambah NEX lain", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            if (found.isEmpty()) {
                Text("Mencari di Wi-Fi...", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
            }
            found.forEach { f ->
                TextButton(onClick = { name = f.name.filter { it.isLetterOrDigit() || it in " -_" }; address = f.url }) {
                    Text("${f.name} · ${f.url}")
                }
            }
            OutlinedTextField(name, { name = it.take(40) }, label = { Text("Nama") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(address, { address = it }, label = { Text("Alamat, mis. 192.168.1.5:8080") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(
                code, { code = it.filter(Char::isDigit).take(6) },
                label = { Text("Kode pairing 6 digit") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            if (address.isNotBlank() && !address.trim().startsWith("https://")) {
                Text("Tanpa HTTPS, token terkirim tanpa enkripsi.", color = NexColors.Danger, style = MaterialTheme.typography.bodySmall)
            }
            Button(enabled = !busy && name.isNotBlank() && address.isNotBlank() && code.length == 6, onClick = {
                val url = HubClient.normalize(address)
                if (url.startsWith("https://")) {
                    run {
                        val fp = withContext(Dispatchers.IO) { HubClient.readFingerprint(url) }
                        confirmFingerprint = url to fp
                    }
                } else {
                    pair(url, null)
                }
            }) { Text("Hubungkan") }
        }

        Text("NEX terdaftar", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        if (nodes.isEmpty()) Text("Belum ada.", color = NexColors.TextSecondary)
        nodes.forEach { node ->
            NexCard(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(node.name, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                Text(node.url, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                Text(statuses[node.url] ?: "Memeriksa...", color = NexColors.TextPrimary, style = MaterialTheme.typography.bodySmall)
                TextButton(enabled = !busy, onClick = {
                    run {
                        withContext(Dispatchers.IO) {
                            localCall(base, current, "POST", "/api/hub/nodes/remove?id=${node.id}")
                            HubSecrets.remove(context, node.url)
                        }
                        reload(current)
                    }
                }) { Text("Hapus", color = NexColors.Danger) }
            }
        }
        Text("Riwayat koneksi (7 hari)", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        NexCard(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (traffic.isEmpty()) Text("Belum ada data.", color = NexColors.TextSecondary)
            val format = java.text.SimpleDateFormat("dd/MM HH:00", java.util.Locale.US)
            traffic.forEach {
                Text(
                    "${format.format(java.util.Date(it.hourMs))} · ${it.ip} · ${it.requests} request",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        TextButton(enabled = !busy, onClick = { run { reload(current) } }) { Text("Muat ulang") }
    }

    confirmFingerprint?.let { (url, fp) ->
        AlertDialog(
            onDismissRequest = { confirmFingerprint = null },
            title = { Text("Cocokkan sidik jari") },
            text = { Text("Bandingkan dengan yang tampil di HP tujuan:\n\n$fp") },
            confirmButton = {
                TextButton(onClick = { confirmFingerprint = null; pair(url, fp) }) { Text("Cocok") }
            },
            dismissButton = { TextButton(onClick = { confirmFingerprint = null }) { Text("Batal") } },
        )
    }
}
