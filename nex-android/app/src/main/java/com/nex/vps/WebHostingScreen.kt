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
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import org.json.JSONObject

data class SiteItem(val name: String, val active: Boolean)

data class AccessItem(val ts: Long, val path: String, val status: Int, val ip: String)

/**
 * Klien HTTP untuk API situs di server NEX VPS. Dipanggil dari thread IO saja.
 * Login memakai FileApi.login agar token dipakai bersama.
 */
object SitesApi {
    private fun conn(url: String, method: String, token: String): HttpURLConnection {
        val c = Net.open(url)
        c.requestMethod = method
        c.connectTimeout = 5000
        c.readTimeout = 15000
        c.setRequestProperty("Authorization", "Bearer $token")
        return c
    }

    private fun errorOf(c: HttpURLConnection): ApiException {
        val body = try {
            c.errorStream?.bufferedReader()?.readText().orEmpty()
        } catch (e: IOException) {
            ""
        }
        val msg = try {
            JSONObject(body).optString("error")
        } catch (e: Exception) {
            ""
        }
        return ApiException(c.responseCode, msg.ifEmpty { "HTTP ${c.responseCode}" })
    }

    private fun postJson(url: String, token: String, body: JSONObject) {
        val c = conn(url, "POST", token)
        try {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body.toString().toByteArray()) }
            if (c.responseCode !in 200..299) throw errorOf(c)
        } finally {
            c.disconnect()
        }
    }

    fun list(base: String, token: String): List<SiteItem> {
        val c = conn(Net.url(base, "/api/sites"), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("sites")
            return (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                SiteItem(o.getString("name"), o.getBoolean("active"))
            }
        } finally {
            c.disconnect()
        }
    }

    fun create(base: String, token: String, name: String) {
        postJson(Net.url(base, "/api/sites"), token, JSONObject().put("name", name))
    }

    fun setActive(base: String, token: String, name: String, active: Boolean) {
        postJson(
            Net.url(base, "/api/sites/toggle"),
            token,
            JSONObject().put("name", name).put("active", active)
        )
    }

    fun delete(base: String, token: String, name: String) {
        postJson(Net.url(base, "/api/sites/delete"), token, JSONObject().put("name", name))
    }

    /** Hostname kosong berarti menghapus hostname situs. */
    fun setHost(base: String, token: String, name: String, hostname: String) {
        postJson(
            Net.url(base, "/api/sites/host"),
            token,
            JSONObject().put("name", name).put("hostname", hostname)
        )
    }

    /** Log akses situs, terbaru dulu, dari endpoint /api/sites/logs. */
    fun logs(base: String, token: String, name: String): List<AccessItem> {
        val c = conn(Net.url(base, "/api/sites/logs?name=${FileApi.enc(name)}&limit=100"), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("logs")
            return (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                AccessItem(o.getLong("ts"), o.getString("path"), o.getInt("status"), o.getString("ip"))
            }
        } finally {
            c.disconnect()
        }
    }

    /** Unggah satu berkas ke folder situs, memakai API file yang sudah ada. */
    fun upload(base: String, token: String, name: String, fileName: String, open: () -> InputStream?) {
        FileApi.upload(base, token, "sites/$name/$fileName", open)
    }
}

/** Sama dengan aturan di server: huruf, angka, '-' dan '_', maksimal 64 karakter. */
private fun validSiteName(s: String): Boolean = s.matches(Regex("[A-Za-z0-9_-]{1,64}"))

private fun formatTime(epochSeconds: Long): String =
    SimpleDateFormat("dd MMM HH:mm:ss", Locale.getDefault()).format(Date(epochSeconds * 1000))

private fun pickedFileName(context: Context, uri: Uri): String {
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) return c.getString(0) ?: "berkas"
    }
    return uri.lastPathSegment ?: "berkas"
}

@Composable
fun WebHostingScreen(base: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var token by remember { mutableStateOf<String?>(null) }
    var sites by remember { mutableStateOf<List<SiteItem>>(emptyList()) }
    var reloadKey by remember { mutableStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var newName by remember { mutableStateOf("") }
    var pendingDelete by remember { mutableStateOf<String?>(null) }
    var hostTarget by remember { mutableStateOf<String?>(null) }
    var hostText by remember { mutableStateOf("") }
    var uploadTarget by remember { mutableStateOf<String?>(null) }
    var logTarget by remember { mutableStateOf<String?>(null) }
    var logItems by remember { mutableStateOf<List<AccessItem>>(emptyList()) }
    var hosting by remember { mutableStateOf<HostingStatus?>(null) }

    BackHandler(onBack = onBack)

    // Semua panggilan jaringan lewat sini: jalan di IO, dan error ditampilkan ke pengguna.
    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = ""
            try {
                val result = withContext(Dispatchers.IO) { work() }
                onOk(result)
            } catch (e: ApiException) {
                // Token kedaluwarsa atau dicabut: minta login ulang.
                if (e.code == 401) token = null
                message = e.message ?: "Gagal"
            } catch (e: IOException) {
                message = "Server tidak terjangkau. Pastikan server RUNNING dan alamatnya benar."
            } finally {
                busy = false
            }
        }
    }

    val uploadLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val target = uploadTarget
        val t = token
        if (uri == null || target == null || t == null) return@rememberLauncherForActivityResult
        val fileName = pickedFileName(context, uri)
        call({
            SitesApi.upload(base, t, target, fileName) { context.contentResolver.openInputStream(uri) }
        }) {
            message = "Berkas $fileName diunggah ke $target"
            reloadKey++
        }
    }

    LaunchedEffect(token, reloadKey) {
        val t = token ?: return@LaunchedEffect
        call({ SitesApi.list(base, t) }) { sites = it }
        call({ HostingStatusApi.fetch(base, t) }) { hosting = it }
    }

    if (token == null) {
        AlertDialog(
            onDismissRequest = onBack,
            title = { Text("Masuk Admin") },
            text = {
                Column {
                    OutlinedTextField(
                        value = password,
                        onValueChange = { password = it },
                        label = { Text("Password admin") },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        modifier = Modifier.fillMaxWidth()
                    )
                    if (message.isNotEmpty()) {
                        Text(message, color = MaterialTheme.colorScheme.error)
                    }
                }
            },
            confirmButton = {
                Button(
                    enabled = password.isNotEmpty() && !busy,
                    onClick = {
                        call({ FileApi.login(base, password) }) {
                            token = it
                            password = ""
                            message = ""
                        }
                    }
                ) { Text("Masuk") }
            },
            dismissButton = { TextButton(onClick = onBack) { Text("Batal") } }
        )
        return
    }

    hostTarget?.let { name ->
        AlertDialog(
            onDismissRequest = { hostTarget = null },
            title = { Text("Hostname $name") },
            text = {
                OutlinedTextField(
                    value = hostText,
                    onValueChange = { hostText = it },
                    label = { Text("Contoh: blog.lan (kosong = hapus)") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val host = hostText.trim()
                    hostTarget = null
                    val t = token ?: return@TextButton
                    call({ SitesApi.setHost(base, t, name, host) }) {
                        message = if (host.isEmpty()) "Hostname $name dihapus." else "Hostname $name: $host"
                    }
                }) { Text("Simpan") }
            },
            dismissButton = { TextButton(onClick = { hostTarget = null }) { Text("Batal") } }
        )
    }

    pendingDelete?.let { name ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            title = { Text("Hapus situs?") },
            text = {
                Text("Situs $name dihapus dari daftar. File di folder sites/$name tidak ikut terhapus.")
            },
            confirmButton = {
                TextButton(onClick = {
                    pendingDelete = null
                    val t = token ?: return@TextButton
                    call({ SitesApi.delete(base, t, name) }) { reloadKey++ }
                }) { Text("Hapus") }
            },
            dismissButton = { TextButton(onClick = { pendingDelete = null }) { Text("Batal") } }
        )
    }

    logTarget?.let { name ->
        AlertDialog(
            onDismissRequest = { logTarget = null },
            title = { Text("Log akses: $name") },
            text = {
                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (logItems.isEmpty()) {
                        Text("Belum ada akses.", color = NexColors.TextSecondary)
                    }
                    logItems.forEach { item ->
                        Column {
                            Text(
                                "${formatTime(item.ts)}  ${item.status}",
                                style = MaterialTheme.typography.bodyMedium,
                                color = if (item.status in 200..299) NexColors.Online else NexColors.Danger
                            )
                            Text(item.path, style = MaterialTheme.typography.bodySmall)
                            Text(
                                "dari ${item.ip}",
                                style = MaterialTheme.typography.bodySmall,
                                color = NexColors.TextSecondary
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val t = token ?: return@TextButton
                    call({ SitesApi.logs(base, t, name) }) { logItems = it }
                }) { Text("Segarkan") }
            },
            dismissButton = { TextButton(onClick = { logTarget = null }) { Text("Tutup") } }
        )
    }

    val validName = validSiteName(newName)
    val activeSites = sites.filter { it.active }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        NexAppBar(title = "Web Hosting", leading = NexIcon.BACK, onLeading = onBack)
        Text(
            "Server: ${Net.url(base)}",
            style = MaterialTheme.typography.bodySmall,
            color = NexColors.TextSecondary
        )

        NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                IconBubble(NexIcon.NETWORK, NexColors.Primary)
                Column(modifier = Modifier.weight(1f)) {
                    Text("Website Aktif", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                    Text(
                        "${activeSites.size} dari ${sites.size} website",
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodySmall
                    )
                }
                StatusPill(
                    if (activeSites.isNotEmpty()) "Online" else "Nonaktif",
                    if (activeSites.isNotEmpty()) NexColors.Online else NexColors.TextSecondary
                )
            }
            activeSites.firstOrNull()?.let { site ->
                Text(
                    Net.url(base, "/sites/${site.name}/"),
                    style = MaterialTheme.typography.bodySmall,
                    color = NexColors.Accent
                )
            }
        }

        if (message.isNotEmpty()) {
            Text(message, color = NexColors.PrimaryLight, style = MaterialTheme.typography.bodyMedium)
        }

        Text("Website Saya", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
        hosting?.let { HostingStatusCard(it) }
        if (sites.isEmpty()) {
            Text(
                "Belum ada website. Tambahkan satu di bawah.",
                style = MaterialTheme.typography.bodyMedium,
                color = NexColors.TextSecondary
            )
        }

        sites.forEach { site ->
            SiteCard(
                site = site,
                base = base,
                busy = busy,
                onToggle = { wanted ->
                    val t = token ?: return@SiteCard
                    call({ SitesApi.setActive(base, t, site.name, wanted) }) { reloadKey++ }
                },
                onUpload = {
                    uploadTarget = site.name
                    uploadLauncher.launch(arrayOf("*/*"))
                },
                onLog = {
                    val t = token ?: return@SiteCard
                    logTarget = site.name
                    logItems = emptyList()
                    call({ SitesApi.logs(base, t, site.name) }) { logItems = it }
                },
                onHost = {
                    hostText = ""
                    hostTarget = site.name
                },
                onDelete = { pendingDelete = site.name }
            )
        }

        // Form tambah website, di bagian bawah seperti pada sketsa.
        NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Tambah Website", color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
            OutlinedTextField(
                value = newName,
                onValueChange = { newName = it.trim() },
                label = { Text("Nama situs") },
                supportingText = { Text("Huruf, angka, - dan _, maksimal 64 karakter") },
                singleLine = true,
                isError = newName.isNotEmpty() && !validName,
                modifier = Modifier.fillMaxWidth()
            )
            Button(
                enabled = validName && !busy,
                onClick = {
                    val t = token ?: return@Button
                    val name = newName
                    call({ SitesApi.create(base, t, name) }) {
                        newName = ""
                        reloadKey++
                    }
                },
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = NexColors.Primary)
            ) { Text("Tambah Website") }
        }
    }
}

/** Satu kartu website: thumbnail, nama, alamat, saklar aktif, dan menu aksi. */
@Composable
private fun SiteCard(
    site: SiteItem,
    base: String,
    busy: Boolean,
    onToggle: (Boolean) -> Unit,
    onUpload: () -> Unit,
    onLog: () -> Unit,
    onHost: () -> Unit,
    onDelete: () -> Unit,
) {
    var menuOpen by remember(site.name) { mutableStateOf(false) }
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(
                modifier = Modifier
                    .size(52.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(NexColors.Primary.copy(alpha = if (site.active) 0.55f else 0.25f)),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    site.name.first().uppercase(),
                    color = NexColors.TextPrimary,
                    style = MaterialTheme.typography.titleLarge
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(site.name, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (site.active) "Online" else "Nonaktif",
                    color = if (site.active) NexColors.Online else NexColors.TextSecondary,
                    style = MaterialTheme.typography.labelMedium
                )
                Text(
                    Net.url(base, "/sites/${site.name}/"),
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Switch(checked = site.active, enabled = !busy, onCheckedChange = onToggle)
            Box {
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .clickable { menuOpen = true },
                    contentAlignment = Alignment.Center
                ) {
                    NexIconView(NexIcon.KEBAB, NexColors.TextSecondary, Modifier.size(20.dp))
                }
                DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                    DropdownMenuItem(text = { Text("Upload file") }, enabled = !busy, onClick = { menuOpen = false; onUpload() })
                    DropdownMenuItem(text = { Text("Log akses") }, enabled = !busy, onClick = { menuOpen = false; onLog() })
                    DropdownMenuItem(text = { Text("Hostname") }, enabled = !busy, onClick = { menuOpen = false; onHost() })
                    DropdownMenuItem(
                        text = { Text("Hapus", color = NexColors.Danger) },
                        enabled = !busy,
                        onClick = { menuOpen = false; onDelete() }
                    )
                }
            }
        }
    }
}
