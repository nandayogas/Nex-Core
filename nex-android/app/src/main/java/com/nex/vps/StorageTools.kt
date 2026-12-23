package com.nex.vps

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Satu hasil pencarian nama di bawah sebuah folder. `path` relatif dari root server. */
data class SearchHit(val path: String, val name: String, val isDir: Boolean, val size: Long)

/** Ukuran satu entri untuk analitik. */
data class UsageRow(val name: String, val isDir: Boolean, val bytes: Long)

/** Hasil analitik satu folder. `totalBytes` mencakup entri yang tidak ikut dikirim karena batas server. */
data class UsageReport(val totalBytes: Long, val truncated: Boolean, val items: List<UsageRow>)

/**
 * Klien untuk endpoint Fase 3 (`/api/storage/*`). Dipanggil dari thread IO saja.
 * Memakai koneksi dan penanganan error yang sama dengan [FileApi].
 */
object StorageApi {
    fun search(base: String, token: String, path: String, query: String, limit: Int = 50): List<SearchHit> {
        val url = Net.url(
            base,
            "/api/storage/search?q=${FileApi.enc(query)}&path=${FileApi.enc(path)}&limit=$limit"
        )
        val c = FileApi.conn(url, "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            val arr = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("hits")
            return (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                SearchHit(
                    path = o.getString("path"),
                    name = o.getString("name"),
                    isDir = o.getString("kind") == "dir",
                    size = o.optLong("size")
                )
            }
        } finally {
            c.disconnect()
        }
    }

    fun analytics(base: String, token: String, path: String): UsageReport {
        val url = Net.url(base, "/api/storage/analytics?path=${FileApi.enc(path)}")
        val c = FileApi.conn(url, "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            val o = JSONObject(c.inputStream.bufferedReader().readText())
            val arr = o.getJSONArray("items")
            val items = (0 until arr.length()).map { i ->
                val row = arr.getJSONObject(i)
                UsageRow(
                    name = row.getString("name"),
                    isDir = row.getString("kind") == "dir",
                    bytes = row.optLong("bytes")
                )
            }
            return UsageReport(
                totalBytes = o.optLong("total_bytes"),
                truncated = o.optBoolean("truncated", false),
                items = items
            )
        } finally {
            c.disconnect()
        }
    }

    /** Pindah file atau folder ke path tujuan. Server menolak jika tujuan sudah ada (409). */
    fun move(base: String, token: String, from: String, to: String) {
        val url = Net.url(base, "/api/storage/move?from=${FileApi.enc(from)}&to=${FileApi.enc(to)}")
        val c = FileApi.conn(url, "POST", token)
        try {
            c.doOutput = true
            c.outputStream.close()
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        } finally {
            c.disconnect()
        }
    }
}

/** Satu baris hasil pencarian. Ketuk: buka folder, atau buka folder tempat berkas berada. */
@Composable
fun SearchHitRow(hit: SearchHit, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(NexColors.Surface)
            .border(1.dp, NexColors.Border, RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        NexIconView(
            if (hit.isDir) NexIcon.FOLDER else NexIcon.FILE,
            if (hit.isDir) NexColors.Folder else NexColors.Accent,
            Modifier.size(30.dp)
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                hit.name,
                style = MaterialTheme.typography.bodyLarge,
                color = NexColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                hit.path,
                style = MaterialTheme.typography.bodySmall,
                color = NexColors.TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
    }
}

/** Dialog analitik: ukuran tiap isi folder, dengan batang relatif terhadap total. */
@Composable
fun AnalyticsDialog(base: String, token: String, path: String, onDismiss: () -> Unit) {
    var report by remember { mutableStateOf<UsageReport?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(path) {
        try {
            report = withContext(Dispatchers.IO) { StorageApi.analytics(base, token, path) }
        } catch (e: Exception) {
            error = e.message ?: "Gagal memuat analitik."
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (path.isEmpty()) "Analitik /" else "Analitik $path") },
        text = {
            val err = error
            val r = report
            when {
                err != null -> Text(err, color = NexColors.Danger)
                r == null -> Text("Menghitung...", color = NexColors.TextSecondary)
                r.items.isEmpty() -> Text("Folder kosong.", color = NexColors.TextSecondary)
                else -> Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        "Total ${formatSize(r.totalBytes)}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = NexColors.TextPrimary
                    )
                    r.items.forEach { item ->
                        val fraction = if (r.totalBytes > 0) {
                            (item.bytes.toFloat() / r.totalBytes.toFloat()).coerceIn(0f, 1f)
                        } else {
                            0f
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    item.name,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = NexColors.TextPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                                Text(
                                    formatSize(item.bytes),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = NexColors.TextSecondary
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(6.dp)
                                    .clip(RoundedCornerShape(3.dp))
                                    .background(NexColors.Border)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth(fraction)
                                        .height(6.dp)
                                        .background(if (item.isDir) NexColors.Folder else NexColors.Accent)
                                )
                            }
                        }
                    }
                    if (r.truncated) {
                        Text(
                            "Hanya entri terbesar yang ditampilkan. Total sudah mencakup semua isi folder.",
                            style = MaterialTheme.typography.bodySmall,
                            color = NexColors.TextSecondary
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Tutup") } }
    )
}
