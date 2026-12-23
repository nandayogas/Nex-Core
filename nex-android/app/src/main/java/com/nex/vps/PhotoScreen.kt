package com.nex.vps

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

private val ALBUM_NAME = Regex("[A-Za-z0-9_-]{1,63}")
private val decodeGate = Semaphore(3)

/** Cache memakai sha256 sebagai nama, jadi isi yang berubah otomatis diunduh ulang. */
private fun loadBitmap(context: Context, base: String, token: String, photo: Photo, maxPx: Int): Bitmap? {
    val dir = File(context.cacheDir, "photos").apply { mkdirs() }
    val file = File(dir, photo.sha256)
    if (!file.exists()) PhotoApi.download(base, token, photo.id, file)
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, bounds)
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / sample > maxPx) sample *= 2
    val bmp = BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })
        ?: return null
    val degrees = runCatching {
        when (ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> 0f
        }
    }.getOrDefault(0f)
    if (degrees == 0f) return bmp
    val matrix = Matrix().apply { postRotate(degrees) }
    return Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, matrix, true)
}

@Composable
private fun PhotoImage(base: String, token: String, photo: Photo, maxPx: Int, scale: ContentScale, modifier: Modifier) {
    val context = LocalContext.current
    var bitmap by remember(photo.sha256, maxPx) { mutableStateOf<Bitmap?>(null) }
    var failed by remember(photo.sha256, maxPx) { mutableStateOf(false) }
    LaunchedEffect(photo.sha256, maxPx) {
        val result = decodeGate.withPermit {
            withContext(Dispatchers.IO) {
                runCatching { loadBitmap(context, base, token, photo, maxPx) }.getOrNull()
            }
        }
        bitmap = result
        failed = result == null
    }
    Box(modifier.background(NexColors.Surface), contentAlignment = Alignment.Center) {
        val b = bitmap
        if (b != null) {
            Image(b.asImageBitmap(), photo.name, Modifier.fillMaxSize(), contentScale = scale)
        } else {
            Text(if (failed) photo.name else "...", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Nama file dari galeri, disesuaikan dengan aturan server (tanpa titik di depan, maksimal 128 byte). */
private fun galleryName(context: Context, uri: Uri): String {
    val raw = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { if (it.moveToFirst()) it.getString(0) else null }
        ?: uri.lastPathSegment ?: "foto"
    val mime = context.contentResolver.getType(uri)
    val ext = raw.substringAfterLast('.', "").ifEmpty {
        mime?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) } ?: "jpg"
    }
    var stem = raw.substringBeforeLast('.').trimStart('.').ifEmpty { "foto" }
    while (stem.toByteArray().size > 100) stem = stem.dropLast(1)
    return "$stem.$ext"
}

@Composable
fun PhotoScreen(base: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var album by remember { mutableStateOf("") } // kosong = semua album
    var albums by remember { mutableStateOf<List<String>>(emptyList()) }
    var target by remember { mutableStateOf("kamera") }
    var photos by remember { mutableStateOf<List<Photo>>(emptyList()) }
    var selected by remember { mutableStateOf<Photo?>(null) }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    BackHandler { onBack() }

    fun task(block: suspend () -> Unit) {
        scope.launch {
            busy = true
            try {
                block()
            } catch (e: ApiException) {
                if (e.code == 401) token = null
                message = e.message ?: "Gagal"
            } catch (e: Exception) {
                message = e.message ?: "Server tidak terjangkau."
            } finally {
                busy = false
            }
        }
    }

    suspend fun reload(t: String) {
        val list = withContext(Dispatchers.IO) { PhotoApi.list(base, t, album) }
        photos = list
        // Daftar album diambil dari foto, tidak ada tabel album terpisah.
        if (album.isEmpty()) albums = list.map { it.album }.distinct().sorted()
    }

    // Pemilih foto sistem: tidak butuh izin galeri.
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(50)) { uris ->
        val t = token
        if (t == null || uris.isEmpty()) return@rememberLauncherForActivityResult
        val into = target.trim()
        task {
            var saved = 0
            var existed = 0
            var failed = 0
            var lastError = ""
            uris.forEachIndexed { i, uri ->
                message = "Mengimpor ${i + 1} dari ${uris.size}..."
                try {
                    val status = withContext(Dispatchers.IO) {
                        PhotoApi.upload(base, t, into, galleryName(context, uri)) {
                            context.contentResolver.openInputStream(uri)
                        }
                    }
                    if (status == "created" || status == "versioned") saved++ else existed++
                } catch (e: Exception) {
                    failed++
                    lastError = e.message.orEmpty()
                }
            }
            message = "$saved disimpan, $existed sudah ada, $failed gagal. $lastError"
            reload(t)
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        TextButton(onClick = onBack) { Text("Kembali") }
        Text("Foto", color = NexColors.TextPrimary, style = MaterialTheme.typography.headlineMedium)
        if (message.isNotEmpty()) Text(message, color = NexColors.TextSecondary)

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
                task {
                    val t = withContext(Dispatchers.IO) { FileApi.login(base, password) }
                    token = t
                    password = ""
                    message = ""
                    reload(t)
                }
            }) { Text("Masuk") }
        } else {
            OutlinedTextField(
                value = target,
                onValueChange = { target = it },
                label = { Text("Album tujuan impor") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            Row {
                Button(enabled = !busy && ALBUM_NAME.matches(target.trim()), onClick = {
                    picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }) { Text("Impor dari galeri") }
                TextButton(enabled = !busy, onClick = { task { reload(current) } }) { Text("Muat ulang") }
            }
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                (listOf("") + albums).forEach { name ->
                    NexChip(name.ifEmpty { "Semua" }, album == name) {
                        if (!busy) {
                            album = name
                            task { reload(current) }
                        }
                    }
                }
            }
            if (photos.isEmpty() && !busy) Text("Belum ada foto.", color = NexColors.TextSecondary)
            if (photos.size >= 500) Text("Menampilkan 500 foto terbaru.", color = NexColors.TextSecondary)
            LazyVerticalGrid(
                columns = GridCells.Adaptive(104.dp),
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                items(photos, key = { it.id }) { photo ->
                    PhotoImage(
                        base, current, photo, 320, ContentScale.Crop,
                        Modifier.aspectRatio(1f).clickable { selected = photo }
                    )
                }
            }
        }
    }

    val open = selected
    val t = token
    if (open != null && t != null) {
        var versions by remember(open.sha256) { mutableStateOf<List<PhotoVersion>>(emptyList()) }
        LaunchedEffect(open.sha256) {
            versions = withContext(Dispatchers.IO) {
                runCatching { PhotoApi.versions(base, t, open.id) }.getOrDefault(emptyList())
            }
        }
        AlertDialog(
            onDismissRequest = { selected = null },
            title = { Text(open.name) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    PhotoImage(base, t, open, 1600, ContentScale.Fit, Modifier.fillMaxWidth().heightIn(min = 200.dp, max = 360.dp))
                    Text("${open.album} · ${formatSize(open.size)}", style = MaterialTheme.typography.bodySmall)
                    versions.forEach { v ->
                        val date = DateFormat.getDateTimeInstance().format(Date(v.createdMs))
                        TextButton(enabled = !busy, onClick = {
                            selected = null
                            task {
                                withContext(Dispatchers.IO) { PhotoApi.restore(base, t, open.id, v.id) }
                                message = "Versi dipulihkan."
                                reload(t)
                            }
                        }) { Text("Pulihkan versi $date (${formatSize(v.size)})") }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { selected = null }) { Text("Tutup") } }
        )
    }
}
