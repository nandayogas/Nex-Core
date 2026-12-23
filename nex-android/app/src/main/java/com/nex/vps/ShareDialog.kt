package com.nex.vps

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

private fun createShare(base: String, token: String, path: String): String {
    val c = FileApi.conn(Net.url(base, "/api/shares?path=${FileApi.enc(path)}"), "POST", token)
    try {
        c.doOutput = true
        c.outputStream.close()
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText()).getString("url_path")
    } finally {
        c.disconnect()
    }
}

/** Membuat link unduh 24 jam untuk satu file, dengan tombol salin. */
@Composable
fun ShareDialog(base: String, token: String, path: String, name: String, onClose: () -> Unit) {
    var link by remember(path) { mutableStateOf<String?>(null) }
    var note by remember(path) { mutableStateOf("Membuat link...") }
    val clipboard = LocalClipboardManager.current

    LaunchedEffect(path) {
        try {
            val (urlPath, ip) = withContext(Dispatchers.IO) {
                createShare(base, token, path) to LanAddress.wifiIpv4()
            }
            val host = if (ip != null) "$ip:${base.substringAfterLast(':')}" else base
            link = Net.url(host, urlPath)
            note = if (ip != null) {
                "Berlaku 24 jam. Akses LAN harus aktif."
            } else {
                "Wi-Fi tidak terhubung: link ini hanya bisa dibuka di HP ini."
            }
        } catch (e: Exception) {
            note = e.message ?: "Gagal membuat link."
        }
    }

    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Bagikan $name") },
        text = { Text(listOfNotNull(link, note).joinToString("\n\n")) },
        confirmButton = {
            TextButton(enabled = link != null, onClick = {
                link?.let { clipboard.setText(AnnotatedString(it)) }
                note = "Link disalin."
            }) { Text("Salin link") }
        },
        dismissButton = { TextButton(onClick = onClose) { Text("Tutup") } }
    )
}
