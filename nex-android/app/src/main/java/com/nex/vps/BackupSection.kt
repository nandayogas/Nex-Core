package com.nex.vps

import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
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
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val MIN_PASSWORD = 8

/**
 * Menu backup dan pemulihan. Data disimpan sebagai zip terenkripsi AES-256.
 * Lokasi file dipilih pengguna lewat Storage Access Framework, jadi tidak perlu izin penyimpanan.
 */
@Composable
fun BackupSection() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var status by remember { mutableStateOf<String?>(null) }
    val passwordOk = password.length >= MIN_PASSWORD
    var confirmRestore by remember { mutableStateOf(false) }

    val exportLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/zip")
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val pw = password
        scope.launch(Dispatchers.IO) {
            val result = exportTo(context, uri, pw)
            withContext(Dispatchers.Main) { status = result }
        }
    }

    val importLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val pw = password
        scope.launch(Dispatchers.IO) {
            val result = importFrom(context, uri, pw)
            withContext(Dispatchers.Main) { status = result }
        }
    }

    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        OutlinedTextField(
            value = password,
            onValueChange = { password = it },
            label = { Text("Password backup (minimal $MIN_PASSWORD karakter)") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth(),
        )
        Button(
            onClick = { exportLauncher.launch("nex-vps-backup.zip") },
            enabled = passwordOk,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = NexColors.Primary),
        ) { Text("Ekspor backup") }
        Button(
            onClick = { confirmRestore = true },
            enabled = passwordOk,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = NexColors.Primary),
        ) { Text("Pulihkan dari backup") }
        Text(
            "Pemulihan menimpa semua data saat ini. Hentikan server dulu. " +
                "Backup tidak bisa dibuka tanpa password yang sama.",
            style = MaterialTheme.typography.bodySmall,
            color = NexColors.TextSecondary,
        )
        if (confirmRestore) {
            androidx.compose.material3.AlertDialog(
                onDismissRequest = { confirmRestore = false },
                title = { Text("Pulihkan backup?") },
                text = { Text("Data saat ini akan diganti isi backup. Satu salinan data lama disimpan di dalam aplikasi.") },
                confirmButton = {
                    androidx.compose.material3.TextButton(onClick = {
                        confirmRestore = false
                        importLauncher.launch(arrayOf("*/*"))
                    }) { Text("Pulihkan") }
                },
                dismissButton = {
                    androidx.compose.material3.TextButton(onClick = { confirmRestore = false }) { Text("Batal") }
                },
            )
        }
        status?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, color = NexColors.TextPrimary)
        }
    }
}

/** Ekspor: buat zip di cache dulu, lalu salin ke lokasi yang dipilih pengguna. */
private fun exportTo(context: Context, uri: android.net.Uri, password: String): String {
    val tmp = File(context.cacheDir, "nex-backup-export.zip")
    try {
        val err = NativeBridge.nativeBackupExport(tmp.absolutePath, password)
        if (err.isNotEmpty()) return "Ekspor gagal: $err"
        val out = context.contentResolver.openOutputStream(uri)
            ?: return "Ekspor gagal: lokasi tujuan tidak bisa ditulis"
        out.use { stream -> tmp.inputStream().use { it.copyTo(stream) } }
        return "Backup tersimpan."
    } catch (e: Exception) {
        return "Ekspor gagal: ${e.message}"
    } finally {
        tmp.delete()
    }
}

/** Impor: salin berkas yang dipilih ke cache, lalu pulihkan dari sana. */
private fun importFrom(context: Context, uri: android.net.Uri, password: String): String {
    val tmp = File(context.cacheDir, "nex-backup-import.zip")
    try {
        val input = context.contentResolver.openInputStream(uri)
            ?: return "Impor gagal: berkas tidak bisa dibaca"
        input.use { src -> tmp.outputStream().use { src.copyTo(it) } }
        val err = NativeBridge.nativeBackupImport(tmp.absolutePath, password)
        return if (err.isEmpty()) {
            "Backup dipulihkan. Tekan Start untuk menjalankan data yang baru."
        } else {
            "Impor gagal: $err"
        }
    } catch (e: Exception) {
        return "Impor gagal: ${e.message}"
    } finally {
        tmp.delete()
    }
}
