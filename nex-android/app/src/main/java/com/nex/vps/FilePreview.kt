package com.nex.vps

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val IMAGE_EXT = setOf("jpg", "jpeg", "png", "webp", "gif", "bmp")
private val TEXT_EXT = setOf("txt", "md", "json", "html", "css", "js", "log", "csv", "xml", "yml", "yaml", "toml", "kt", "rs")
private const val MAX_IMAGE_BYTES = 8L * 1024 * 1024
private const val MAX_TEXT_BYTES = 64L * 1024

private fun extOf(name: String) = name.substringAfterLast('.', "").lowercase()

fun isImageFile(name: String) = extOf(name) in IMAGE_EXT
fun isTextFile(name: String) = extOf(name) in TEXT_EXT

/** 0 = semua, 1 = folder, 2 = gambar, 3 = teks, 4 = lainnya. */
val FILTER_LABELS = listOf("Semua", "Folder", "Gambar", "Teks", "Lainnya")

fun matchesKind(item: FileItem, kind: Int): Boolean = when (kind) {
    1 -> item.isDir
    2 -> !item.isDir && isImageFile(item.name)
    3 -> !item.isDir && isTextFile(item.name)
    4 -> !item.isDir && !isImageFile(item.name) && !isTextFile(item.name)
    else -> true
}

private class Preview(val image: Bitmap? = null, val text: String? = null, val error: String? = null)

private fun loadPreview(base: String, token: String, path: String, item: FileItem): Preview {
    val image = isImageFile(item.name)
    if (!image && !isTextFile(item.name)) return Preview(error = "Preview belum tersedia untuk jenis file ini.")
    if (item.size > (if (image) MAX_IMAGE_BYTES else MAX_TEXT_BYTES)) {
        return Preview(error = "File terlalu besar untuk preview. Unduh saja.")
    }
    val c = FileApi.conn(Net.url(base, "/api/files/download?path=${FileApi.enc(path)}"), "GET", token)
    try {
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        val bytes = c.inputStream.use { it.readBytes() }
        if (!image) return Preview(text = bytes.toString(Charsets.UTF_8))
        // Perkecil gambar besar supaya HP RAM kecil tidak kehabisan memori.
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / sample > 1600) sample *= 2
        val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
        return if (bmp != null) Preview(image = bmp) else Preview(error = "Gambar tidak bisa dibaca.")
    } finally {
        c.disconnect()
    }
}

@Composable
fun FilePreviewDialog(base: String, token: String, path: String, item: FileItem, onClose: () -> Unit) {
    var preview by remember(path) { mutableStateOf<Preview?>(null) }
    LaunchedEffect(path) {
        preview = try {
            withContext(Dispatchers.IO) { loadPreview(base, token, path, item) }
        } catch (e: Exception) {
            Preview(error = e.message ?: "Gagal memuat preview.")
        }
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(item.name) },
        text = {
            val p = preview
            val image = p?.image
            val text = p?.text
            when {
                p == null -> Text("Memuat...")
                image != null -> Image(image.asImageBitmap(), contentDescription = item.name, modifier = Modifier.heightIn(max = 400.dp))
                text != null -> Text(
                    text,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.heightIn(max = 400.dp).verticalScroll(rememberScrollState())
                )
                else -> Text(p.error.orEmpty())
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Tutup") } }
    )
}
