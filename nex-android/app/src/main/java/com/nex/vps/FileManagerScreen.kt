package com.nex.vps

import androidx.compose.foundation.layout.height
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.sp
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.foundation.lazy.itemsIndexed

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.io.IOException
import java.io.InputStream
import java.net.ConnectException
import java.net.HttpURLConnection
import java.net.URLEncoder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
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

    internal fun conn(url: String, method: String, token: String?): HttpURLConnection {
        val c = Net.open(url)
        c.requestMethod = method
        c.connectTimeout = 5000
        c.readTimeout = 15000
        if (token != null) c.setRequestProperty("Authorization", "Bearer $token")
        return c
    }

    internal fun errorOf(c: HttpURLConnection): ApiException {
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
        val c = conn(Net.url(base, "/api/auth/login"), "POST", null)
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
        val c = conn(Net.url(base, "/api/files?path=${enc(path)}"), "GET", token)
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

    /** Permintaan POST tanpa body; dipakai untuk mkdir, delete, dan rename. */
    private fun postNoBody(url: String, token: String) {
        val c = conn(url, "POST", token)
        try {
            c.doOutput = true
            c.outputStream.close()
            if (c.responseCode !in 200..299) throw errorOf(c)
        } finally {
            c.disconnect()
        }
    }

    fun mkdir(base: String, token: String, path: String) {
        postNoBody(Net.url(base, "/api/files/mkdir?path=${enc(path)}"), token)
    }

    fun delete(base: String, token: String, path: String) {
        postNoBody(Net.url(base, "/api/files/delete?path=${enc(path)}"), token)
    }

    fun rename(base: String, token: String, from: String, to: String) {
        postNoBody(Net.url(base, "/api/files/rename?from=${enc(from)}&to=${enc(to)}"), token)
    }

    fun copy(base: String, token: String, from: String, to: String) {
        postNoBody(Net.url(base, "/api/files/copy?from=${enc(from)}&to=${enc(to)}"), token)
    }

    /**
     * Unggah satu berkas dengan body mentah, dialirkan (tidak dimuat penuh ke memori).
     * Server bisa menolak lebih awal (misalnya 409) dan memutus koneksi di tengah kirim;
     * dalam kasus itu jawaban server tetap dibaca.
     */
    fun upload(
        base: String,
        token: String,
        path: String,
        open: () -> InputStream?,
        onSent: (Long) -> Unit = {},
    ) {
        val c = conn(Net.url(base, "/api/files/upload?path=${enc(path)}"), "POST", token)
        try {
            val input = open() ?: throw IOException("berkas tidak bisa dibuka")
            c.doOutput = true
            c.setChunkedStreamingMode(64 * 1024)
            c.setRequestProperty("Content-Type", "application/octet-stream")
            val copyError: IOException? = try {
                input.use { src ->
                    c.outputStream.use { dst ->
                        val buffer = ByteArray(64 * 1024)
                        var sent = 0L
                        while (true) {
                            val n = src.read(buffer)
                            if (n < 0) break
                            dst.write(buffer, 0, n)
                            sent += n
                            onSent(sent)
                        }
                    }
                }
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

internal fun formatSize(b: Long): String = when {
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
/** Ukuran berkas yang dipilih, atau -1 jika penyedia berkas tidak memberitahukannya. */
private fun pickedSize(context: Context, uri: Uri): Long =
    context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use {
        if (it.moveToFirst() && !it.isNull(0)) it.getLong(0) else -1L
    } ?: -1L

private fun startDownload(context: Context, base: String, token: String, path: String, name: String) {
    val url = Net.url(base, "/api/files/download?path=${FileApi.enc(path)}")
    if (Net.https) {
        downloadPinned(context.applicationContext, url, token, name)
        return
    }
    val request = DownloadManager.Request(Uri.parse(url))
        .addRequestHeader("Authorization", "Bearer $token")
        .setTitle(name)
        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
        .setDestinationInExternalFilesDir(context, Environment.DIRECTORY_DOWNLOADS, name)
    context.getSystemService(DownloadManager::class.java).enqueue(request)
}

/** Unduhan HTTPS lewat koneksi aplikasi, karena DownloadManager menolak sertifikat sendiri. */
private fun downloadPinned(context: Context, url: String, token: String, name: String) {
    val main = android.os.Handler(android.os.Looper.getMainLooper())
    fun toast(text: String) {
        main.post { android.widget.Toast.makeText(context, text, android.widget.Toast.LENGTH_LONG).show() }
    }
    toast("Mengunduh $name...")
    Thread {
        val dir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)
        val safeName = java.io.File(name).name
        val part = java.io.File(dir, "$safeName.part")
        try {
            val c = FileApi.conn(url, "GET", token)
            try {
                if (c.responseCode != 200) throw FileApi.errorOf(c)
                c.inputStream.use { input -> part.outputStream().use { input.copyTo(it) } }
            } finally {
                c.disconnect()
            }
            if (!part.renameTo(java.io.File(dir, safeName))) throw IOException("gagal menyimpan berkas")
            toast("Tersimpan: $safeName")
        } catch (e: Exception) {
            part.delete()
            toast("Unduhan gagal: ${e.message}")
        }
    }.start()
}

/** Satu baris berkas atau folder. Tombol Aksi membuka menu ganti nama, hapus, dan unduh. */
@Composable
private fun EntryRow(
    entry: FileItem,
    onOpen: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    onDownload: () -> Unit,
    onMove: () -> Unit,
    onCopy: () -> Unit,
    onShare: () -> Unit
) {
    var menuOpen by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(NexColors.Surface)
            .border(1.dp, NexColors.Border, RoundedCornerShape(14.dp))
            .clickable(onClick = onOpen)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        NexIconView(
            if (entry.isDir) NexIcon.FOLDER else NexIcon.FILE,
            if (entry.isDir) NexColors.Folder else NexColors.Accent,
            Modifier.size(30.dp)
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                entry.name,
                style = MaterialTheme.typography.bodyLarge,
                color = NexColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                if (entry.isDir) "Folder" else formatSize(entry.size),
                style = MaterialTheme.typography.bodySmall,
                color = NexColors.TextSecondary
            )
        }
        Box {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(CircleShape)
                    .clickable { menuOpen = true },
                contentAlignment = Alignment.Center
            ) {
                NexIconView(NexIcon.KEBAB, NexColors.TextSecondary, Modifier.size(20.dp))
            }
            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                DropdownMenuItem(
                    text = { Text("Ganti nama") },
                    onClick = { menuOpen = false; onRename() }
                )
                DropdownMenuItem(
                    text = { Text("Pindah") },
                    onClick = { menuOpen = false; onMove() }
                )
                if (!entry.isDir) {
                    DropdownMenuItem(
                        text = { Text("Salin") },
                        onClick = { menuOpen = false; onCopy() }
                    )
                    DropdownMenuItem(
                        text = { Text("Bagikan") },
                        onClick = { menuOpen = false; onShare() }
                    )
                    DropdownMenuItem(
                        text = { Text("Unduh") },
                        onClick = { menuOpen = false; onDownload() }
                    )
                }
                DropdownMenuItem(
                    text = { Text("Hapus", color = NexColors.Danger) },
                    onClick = { menuOpen = false; onDelete() }
                )
            }
        }
    }
}

/** Satu tombol di bilah aksi bawah: ikon di atas, label di bawah. */
@Composable
private fun FileAction(icon: NexIcon, label: String, enabled: Boolean = true, onClick: () -> Unit) {
    Column(
        modifier = Modifier
            .clip(RoundedCornerShape(12.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        NexIconView(icon, if (enabled) NexColors.PrimaryLight else NexColors.TextSecondary, Modifier.size(22.dp))
        Text(label, style = MaterialTheme.typography.labelMedium, color = if (enabled) NexColors.TextPrimary else NexColors.TextSecondary)
    }
}

@Composable
fun FileManagerScreen(base: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var path by remember { mutableStateOf("") }
    var entries by remember { mutableStateOf<List<FileItem>>(emptyList()) }
    // Folder dan reloadKey asal isi `entries`, supaya daftar lama tidak pernah tampil di folder lain.
    var loadedFor by remember { mutableStateOf<Pair<String, Int>?>(null) }
    var loading by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableStateOf(0) }
    var showMkdir by remember { mutableStateOf(false) }
    var newFolder by remember { mutableStateOf("") }
    var renameTarget by remember { mutableStateOf<FileItem?>(null) }
    var renameText by remember { mutableStateOf("") }
    var deleteTarget by remember { mutableStateOf<FileItem?>(null) }
    var moveTarget by remember { mutableStateOf<FileItem?>(null) }
    var moveText by remember { mutableStateOf("") }
    var copyTarget by remember { mutableStateOf<FileItem?>(null) }
    var copyText by remember { mutableStateOf("") }
    var progress by remember { mutableStateOf<String?>(null) }
    // Pencarian hanya di folder yang sedang dibuka, dan dikosongkan saat pindah folder.
    var query by remember(path) { mutableStateOf("") }
    var sortBySize by remember { mutableStateOf(false) }
    var kind by remember { mutableStateOf(0) }
    var previewTarget by remember(path) { mutableStateOf<FileItem?>(null) }
    var shareTarget by remember(path) { mutableStateOf<FileItem?>(null) }
    // Pencarian server: mencari nama di seluruh subfolder, bukan hanya folder yang dibuka.
    var serverSearch by remember { mutableStateOf(false) }
    var serverHits by remember { mutableStateOf<List<SearchHit>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }
    var showAnalytics by remember { mutableStateOf(false) }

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
        call({
            val total = pickedSize(context, uri)
            try {
                FileApi.upload(
                    base, t, target,
                    open = { context.contentResolver.openInputStream(uri) },
                    onSent = { sent ->
                        progress = if (total > 0) "Upload ${(sent * 100 / total).coerceAtMost(100)}%"
                        else "Upload ${formatSize(sent)}"
                    },
                )
            } finally {
                progress = null
            }
        }) { reloadKey += 1 }
    }

    LaunchedEffect(token, path, reloadKey) {
        val t = token ?: return@LaunchedEffect
        // Dijalankan di coroutine milik efek ini: pindah folder membatalkan permintaan lama.
        val key = path to reloadKey
        loading = true
        message = null
        try {
            entries = withContext(Dispatchers.IO) { FileApi.list(base, t, key.first) }
            loadedFor = key
        } catch (e: CancellationException) {
            throw e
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
        }
        loading = false
    }

    // Debounce 350 ms: request baru dikirim setelah pengguna berhenti mengetik.
    LaunchedEffect(serverSearch, query, path, token) {
        val t = token ?: return@LaunchedEffect
        if (!serverSearch || query.isBlank()) {
            serverHits = emptyList()
            searching = false
            return@LaunchedEffect
        }
        searching = true
        delay(350)
        try {
            serverHits = withContext(Dispatchers.IO) { StorageApi.search(base, t, path, query.trim()) }
        } catch (e: CancellationException) {
            throw e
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
            message = e.message ?: "Pencarian gagal."
        }
        searching = false
    }

    val loaded = if (loadedFor == path to reloadKey) entries else emptyList()
    val matched = loaded.filter { it.name.contains(query.trim(), ignoreCase = true) && matchesKind(it, kind) }
    // Urutan nama datang dari server. Urut ukuran: folder tetap di atas, file terbesar dulu.
    val visible = if (sortBySize) {
        matched.sortedWith(compareByDescending<FileItem> { it.isDir }.thenByDescending { it.size })
    } else {
        matched
    }

    // Tombol back HP: naik satu folder, atau tutup File Manager jika sudah di root.
    BackHandler {
        if (token != null && path.isNotEmpty()) {
            path = path.substringBeforeLast('/', "")
        } else {
            onBack()
        }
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

    renameTarget?.let { target ->
        val newName = renameText.trim()
        AlertDialog(
            onDismissRequest = { renameTarget = null },
            title = { Text("Ganti nama") },
            text = {
                OutlinedTextField(
                    value = renameText,
                    onValueChange = { renameText = it },
                    label = { Text("Nama baru") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    enabled = newName.isNotEmpty() && !newName.contains('/') && newName != target.name,
                    onClick = {
                        renameTarget = null
                        call({
                            FileApi.rename(base, current, joinPath(path, target.name), joinPath(path, newName))
                        }) { reloadKey += 1 }
                    }
                ) { Text("Simpan") }
            },
            dismissButton = { TextButton(onClick = { renameTarget = null }) { Text("Batal") } }
        )
    }

    moveTarget?.let { target ->
        val folder = moveText.trim().trim('/')
        AlertDialog(
            onDismissRequest = { moveTarget = null },
            title = { Text("Pindah ${target.name}") },
            text = {
                OutlinedTextField(
                    value = moveText,
                    onValueChange = { moveText = it },
                    label = { Text("Folder tujuan") },
                    supportingText = { Text("Contoh foto/2026. Kosong = folder utama.") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    enabled = folder != path,
                    onClick = {
                        moveTarget = null
                        call({
                            StorageApi.move(base, current, joinPath(path, target.name), joinPath(folder, target.name))
                        }) { reloadKey += 1 }
                    }
                ) { Text("Pindahkan") }
            },
            dismissButton = { TextButton(onClick = { moveTarget = null }) { Text("Batal") } }
        )
    }

    copyTarget?.let { target ->
        val destination = copyText.trim().trim('/')
        AlertDialog(
            onDismissRequest = { copyTarget = null },
            title = { Text("Salin ${target.name}") },
            text = {
                OutlinedTextField(
                    value = copyText,
                    onValueChange = { copyText = it },
                    label = { Text("Simpan salinan sebagai") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    enabled = destination.isNotEmpty(),
                    onClick = {
                        copyTarget = null
                        call({ FileApi.copy(base, current, joinPath(path, target.name), destination) }) {
                            reloadKey += 1
                        }
                    }
                ) { Text("Salin") }
            },
            dismissButton = { TextButton(onClick = { copyTarget = null }) { Text("Batal") } }
        )
    }

    deleteTarget?.let { target ->
        AlertDialog(
            onDismissRequest = { deleteTarget = null },
            title = { Text("Hapus ${if (target.isDir) "folder" else "file"}?") },
            text = {
                Text(
                    if (target.isDir) "\"${target.name}\" akan dihapus. Folder harus kosong."
                    else "\"${target.name}\" akan dihapus permanen."
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    deleteTarget = null
                    call({ FileApi.delete(base, current, joinPath(path, target.name)) }) {
                        reloadKey += 1
                    }
                }) { Text("Hapus", color = NexColors.Danger) }
            },
            dismissButton = { TextButton(onClick = { deleteTarget = null }) { Text("Batal") } }
        )
    }

    if (showAnalytics) {
        AnalyticsDialog(base, current, path) { showAnalytics = false }
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        NexAppBar(title = "File Manager", leading = NexIcon.BACK, onLeading = onBack)

        // Jalur folder. Bagian bisa diklik untuk langsung ke folder itu. Panah kiri naik satu folder.
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .background(NexColors.Surface)
                .border(1.dp, NexColors.Border, RoundedCornerShape(12.dp))
                .padding(horizontal = 10.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (path.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .size(28.dp)
                        .clip(CircleShape)
                        .clickable { path = path.substringBeforeLast('/', "") },
                    contentAlignment = Alignment.Center
                ) {
                    NexIconView(NexIcon.BACK, NexColors.TextSecondary, Modifier.size(16.dp))
                }
                Spacer(Modifier.width(8.dp))
            }
            Text(
                "/",
                style = MaterialTheme.typography.bodyLarge,
                color = NexColors.Accent,
                modifier = Modifier.clickable { path = "" }.padding(end = 6.dp)
            )
            val parts = if (path.isEmpty()) emptyList() else path.split('/')
            parts.forEachIndexed { i, part ->
                Text(
                    part,
                    style = MaterialTheme.typography.bodyLarge,
                    color = if (i == parts.lastIndex) NexColors.TextPrimary else NexColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .clickable { path = parts.take(i + 1).joinToString("/") }
                        .padding(end = 6.dp)
                )
                if (i != parts.lastIndex) {
                    Text("›", style = MaterialTheme.typography.bodyLarge, color = NexColors.TextSecondary)
                    Spacer(Modifier.width(6.dp))
                }
            }
        }

        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            label = { Text("Cari di folder ini") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            FILTER_LABELS.forEachIndexed { i, label ->
                NexChip(label, selected = kind == i, onClick = { kind = i })
            }
            NexChip("Semua subfolder", selected = serverSearch, onClick = { serverSearch = !serverSearch })
        }

        val tokenNow = token
        shareTarget?.let { item ->
            if (tokenNow != null) {
                ShareDialog(base, tokenNow, joinPath(path, item.name), item.name) { shareTarget = null }
            }
        }
        previewTarget?.let { item ->
            if (tokenNow != null) {
                FilePreviewDialog(base, tokenNow, joinPath(path, item.name), item) { previewTarget = null }
            }
        }

        if (busy || loading) Text(progress ?: "Memproses...", style = MaterialTheme.typography.bodySmall, color = NexColors.TextSecondary)
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }

        LazyColumn(
            modifier = Modifier.fillMaxWidth().weight(1f),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (serverSearch) {
                if (query.isBlank()) {
                    item { Text("Ketik nama yang dicari.", style = MaterialTheme.typography.bodyMedium, color = NexColors.TextSecondary) }
                } else if (searching) {
                    item { Text("Mencari...", style = MaterialTheme.typography.bodyMedium, color = NexColors.TextSecondary) }
                } else if (serverHits.isEmpty() && message == null) {
                    item { Text("Tidak ditemukan di bawah folder ini.", style = MaterialTheme.typography.bodyMedium, color = NexColors.TextSecondary) }
                }
                items(serverHits) { hit ->
                    SearchHitRow(hit) {
                        // Folder dibuka langsung; berkas membuka folder tempat ia berada.
                        path = if (hit.isDir) hit.path else hit.path.substringBeforeLast('/', "")
                        serverSearch = false
                        query = ""
                    }
                }
            } else {
            if (visible.isEmpty() && !busy && !loading && message == null) {
                item { Text(if (query.isBlank()) "Folder kosong." else "Tidak ditemukan.", style = MaterialTheme.typography.bodyMedium, color = NexColors.TextSecondary) }
            }
            items(visible) { entry ->
                EntryRow(
                    entry = entry,
                    onOpen = { if (entry.isDir) path = joinPath(path, entry.name) else previewTarget = entry },
                    onRename = {
                        renameText = entry.name
                        renameTarget = entry
                    },
                    onDelete = { deleteTarget = entry },
                    onShare = { shareTarget = entry },
                    onCopy = {
                        copyText = joinPath(path, "salinan-${entry.name}")
                        copyTarget = entry
                    },
                    onMove = {
                        moveText = path
                        moveTarget = entry
                    },
                    onDownload = {
                        startDownload(context, base, current, joinPath(path, entry.name), entry.name)
                    }
                )
            }
            }
        }

        // Bilah aksi bawah: buat folder, upload, urutan, dan muat ulang.
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(NexColors.Surface)
                .border(1.dp, NexColors.Border, RoundedCornerShape(16.dp))
                .padding(vertical = 8.dp),
            horizontalArrangement = Arrangement.SpaceEvenly
        ) {
            FileAction(NexIcon.FOLDER, "Buat folder", enabled = !busy) { showMkdir = true }
            FileAction(NexIcon.UPLOAD, "Upload", enabled = !busy) { pickFile.launch(arrayOf("*/*")) }
            FileAction(NexIcon.SORT, if (sortBySize) "Ukuran" else "Nama") { sortBySize = !sortBySize }
            FileAction(NexIcon.CLOUD, "Analitik", enabled = !busy) { showAnalytics = true }
            FileAction(NexIcon.KEBAB, "Muat ulang") { reloadKey += 1 }
        }
    }
}
