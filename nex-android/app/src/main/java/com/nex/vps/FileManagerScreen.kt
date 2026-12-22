package com.nex.vps

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import java.io.IOException
import java.io.InputStream
import java.net.ConnectException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class FileItem(val name: String, val isDir: Boolean, val size: Long)

class ApiException(val code: Int, msg: String) : Exception(msg)

/**
 * Klien HTTP untuk API file di server NEX VPS. Dipanggil dari thread IO saja.
 * Token tidak disimpan ke disk; hanya hidup selama layar File Manager terbuka.
 */
object FileApi {
    fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun conn(url: String, method: String, token: String?): HttpURLConnection {
        val c = URL(url).openConnection() as HttpURLConnection
        c.requestMethod = method
        c.connectTimeout = 5000
        c.readTimeout = 15000
        if (token != null) c.setRequestProperty("Authorization", "Bearer $token")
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

    fun login(base: String, password: String): String {
        val c = conn("http://$base/api/auth/login", "POST", null)
        try {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(JSONObject().put("password", password).toString().toByteArray()) }
            if (c.responseCode !in 200..299) throw errorOf(c)
            return JSONObject(c.inputStream.bufferedReader().readText()).getString("token")
        } finally {
            c.disconnect()
        }
    }

    fun list(base: String, token: String, path: String): List<FileItem> {
        val c = conn("http://$base/api/files?path=${enc(path)}", "GET", token)
        try {
            if (c.responseCode !in 200..299) throw errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("items")
            return (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                FileItem(o.getString("name"), o.getString("kind") == "dir", o.optLong("size"))
            }
        } finally {
            c.disconnect()
        }
    }

    fun mkdir(base: String, token: String, path: String) {
        val c = conn("http://$base/api/files/mkdir?path=${enc(path)}", "POST", token)
        try {
            c.doOutput = true
            c.outputStream.close()
            if (c.responseCode !in 200..299) throw errorOf(c)
        } finally {
            c.disconnect()
        }
    }

    /**
     * Unggah satu berkas dengan body mentah, dialirkan (tidak dimuat penuh ke memori).
     * Server bisa menolak lebih awal (misalnya 409) dan memutus koneksi di tengah kirim;
     * dalam kasus itu jawaban server tetap dibaca.
     */
    fun upload(base: String, token: String, path: String, open: () -> InputStream?) {
        val c = conn("http://$base/api/files/upload?path=${enc(path)}", "POST", token)
        try {
            val input = open() ?: throw IOException("berkas tidak bisa dibuka")
            c.doOutput = true
            c.setChunkedStreamingMode(64 * 1024)
            c.setRequestProperty("Content-Type", "application/octet-stream")
            val copyError: IOException? = try {
                input.use { src -> c.outputStream.use { dst -> src.copyTo(dst) } }
                null
            } catch (e: IOException) {
                e
            }
            val code = try {
                c.responseCode
            } catch (e: IOException) {
                throw copyError ?: e
            }
            if (code !in 200..299) throw errorOf(c)
        } finally {
            c.disconnect()
        }
    }
}

private fun joinPath(dir: String, name: String): String = if (dir.isEmpty()) name else "$dir/$name"

private fun formatSize(b: Long): String = when {
    b < 1024 -> "$b B"
    b < 1024L * 1024 -> "${b / 1024} KB"
    b < 1024L * 1024 * 1024 -> "${b / (1024 * 1024)} MB"
    else -> "${b / (1024L * 1024 * 1024)} GB"
}

private fun displayName(context: Context, uri: Uri): String {
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) return c.getString(0) ?: "berkas"
    }
    return uri.lastPathSegment ?: "berkas"
}

/** Unduhan lewat DownloadManager, disimpan di folder aplikasi (tanpa izin penyimpanan tambahan). */
private fun startDownload(context: Context, base: String, token: String, path: String, name: String) {
    val url = "http://$base/api/files/download?path=${FileApi.enc(path)}"
    val request = DownloadManager.Request(Uri.parse(url))
        .addRequestHeader("Authorization", "Bearer $token")
        .setTitle(name)
        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
        .setDestinationInExternalFilesDir(context, Environment.DIRECTORY_DOWNLOADS, name)
    context.getSystemService(DownloadManager::class.java).enqueue(request)
}

@Composable
fun FileManagerScreen(base: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var path by remember { mutableStateOf("") }
    var entries by remember { mutableStateOf<List<FileItem>>(emptyList()) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableStateOf(0) }
    var showMkdir by remember { mutableStateOf(false) }
    var newFolder by remember { mutableStateOf("") }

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

    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        val t = token ?: return@rememberLauncherForActivityResult
        if (uri == null) return@rememberLauncherForActivityResult
        val target = joinPath(path, displayName(context, uri))
        call({ FileApi.upload(base, t, target) { context.contentResolver.openInputStream(uri) } }) {
            reloadKey += 1
        }
    }

    LaunchedEffect(token, path, reloadKey) {
        val t = token ?: return@LaunchedEffect
        call({ FileApi.list(base, t, path) }) { entries = it }
    }

    val current = token
    if (current == null) {
        Column(
            modifier = Modifier.fillMaxSize().padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text("File Manager", style = MaterialTheme.typography.headlineMedium)
            Text(
                "Masuk dengan password admin untuk mengakses file.",
                style = MaterialTheme.typography.bodyMedium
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

    if (showMkdir) {
        AlertDialog(
            onDismissRequest = { showMkdir = false },
            title = { Text("Buat folder") },
            text = {
                OutlinedTextField(
                    value = newFolder,
                    onValueChange = { newFolder = it },
                    label = { Text("Nama folder") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    enabled = newFolder.isNotBlank() && !newFolder.contains('/'),
                    onClick = {
                        val name = newFolder.trim()
                        showMkdir = false
                        newFolder = ""
                        call({ FileApi.mkdir(base, current, joinPath(path, name)) }) {
                            reloadKey += 1
                        }
                    }
                ) { Text("Buat") }
            },
            dismissButton = { TextButton(onClick = { showMkdir = false }) { Text("Batal") } }
        )
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text("File Manager", style = MaterialTheme.typography.headlineMedium)
        Text("Lokasi: /$path", style = MaterialTheme.typography.bodyMedium)

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = onBack) { Text("Kembali") }
            TextButton(enabled = path.isNotEmpty(), onClick = { path = path.substringBeforeLast('/', "") }) {
                Text("Atas")
            }
            TextButton(onClick = { reloadKey += 1 }) { Text("Muat ulang") }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(enabled = !busy, onClick = { showMkdir = true }) { Text("Buat folder") }
            Button(enabled = !busy, onClick = { pickFile.launch(arrayOf("*/*")) }) { Text("Upload") }
        }

        if (busy) Text("Memproses...", style = MaterialTheme.typography.bodySmall)
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }

        LazyColumn(
            modifier = Modifier.fillMaxWidth().weight(1f),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            if (entries.isEmpty() && !busy && message == null) {
                item { Text("Folder kosong.", style = MaterialTheme.typography.bodyMedium) }
            }
            items(entries) { entry ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(enabled = entry.isDir) { path = joinPath(path, entry.name) }
                        .padding(vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(entry.name, style = MaterialTheme.typography.bodyLarge)
                        Text(
                            if (entry.isDir) "Folder" else formatSize(entry.size),
                            style = MaterialTheme.typography.bodySmall
                        )
                    }
                    if (!entry.isDir) {
                        TextButton(onClick = {
                            startDownload(context, base, current, joinPath(path, entry.name), entry.name)
                        }) { Text("Unduh") }
                    }
                }
            }
        }
    }
}
