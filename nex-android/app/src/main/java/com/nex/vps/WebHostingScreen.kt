package com.nex.vps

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
import java.net.URL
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
        val c = URL(url).openConnection() as HttpURLConnection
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
        val c = conn("http://$base/api/sites", "GET", token)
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
        postJson("http://$base/api/sites", token, JSONObject().put("name", name))
    }

    fun setActive(base: String, token: String, name: String, active: Boolean) {
        postJson(
            "http://$base/api/sites/toggle",
            token,
            JSONObject().put("name", name).put("active", active)
        )
    }

    fun delete(base: String, token: String, name: String) {
        postJson("http://$base/api/sites/delete", token, JSONObject().put("name", name))
    }

    /** Hostname kosong berarti menghapus hostname situs. */
    fun setHost(base: String, token: String, name: String, hostname: String) {
        postJson(
            "http://$base/api/sites/host",
            token,
            JSONObject().put("name", name).put("hostname", hostname)
        )
    }

    /** Log akses situs, terbaru dulu, dari endpoint /api/sites/logs. */
    fun logs(base: String, token: String, name: String): List<AccessItem> {
        val c = conn("http://$base/api/sites/logs?name=${FileApi.enc(name)}&limit=100", "GET", token)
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

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            TextButton(onClick = onBack) { Text("← Kembali") }
            Text("Web Hosting", style = MaterialTheme.typography.headlineSmall)
        }

        Text(
            "Server: http://$base",
            style = MaterialTheme.typography.bodySmall,
            color = NexColors.TextSecondary
        )

        Surface(
            color = NexColors.Surface,
            shape = RoundedCornerShape(12.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Tambah Website", style = MaterialTheme.typography.titleMedium)
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it.trim() },
                    label = { Text("Nama situs") },
                    supportingText = {
                        Text("Huruf, angka, - dan _, maksimal 64 karakter")
                    },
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
                    modifier = Modifier.fillMaxWidth()
                ) { Text("Tambah Website") }
            }
        }

        if (message.isNotEmpty()) {
            Text(message, color = MaterialTheme.colorScheme.primary)
        }

        if (sites.isEmpty()) {
            Text(
                "Belum ada website. Tambahkan satu di atas.",
                style = MaterialTheme.typography.bodyMedium,
                color = NexColors.TextSecondary
            )
        }

        sites.forEach { site ->
            Surface(
                color = NexColors.Surface,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(site.name, style = MaterialTheme.typography.titleMedium)
                    Text(
                        if (site.active) "Online" else "Nonaktif",
                        color = if (site.active) NexColors.Online else NexColors.TextSecondary
                    )
                    Text(
                        "http://$base/sites/${site.name}/",
                        style = MaterialTheme.typography.bodySmall,
                        color = NexColors.TextSecondary
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text("Aktif", style = MaterialTheme.typography.bodyMedium)
                        Switch(
                            checked = site.active,
                            enabled = !busy,
                            onCheckedChange = { wanted ->
                                val t = token ?: return@Switch
                                call({ SitesApi.setActive(base, t, site.name, wanted) }) { reloadKey++ }
                            }
                        )
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Button(
                            enabled = !busy,
                            onClick = {
                                uploadTarget = site.name
                                uploadLauncher.launch(arrayOf("*/*"))
                            }
                        ) { Text("Upload") }
                        TextButton(
                            enabled = !busy,
                            onClick = {
                                val t = token ?: return@TextButton
                                logTarget = site.name
                                logItems = emptyList()
                                call({ SitesApi.logs(base, t, site.name) }) { logItems = it }
                            }
                        ) { Text("Log") }
                        TextButton(
                            enabled = !busy,
                            onClick = {
                                hostText = ""
                                hostTarget = site.name
                            }
                        ) { Text("Host") }
                        TextButton(
                            enabled = !busy,
                            onClick = { pendingDelete = site.name }
                        ) { Text("Hapus", color = NexColors.Danger) }
                    }
                }
            }
        }
    }
}
