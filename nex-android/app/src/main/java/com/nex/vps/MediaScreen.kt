package com.nex.vps

import android.net.Uri
import android.widget.MediaController
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private data class Media(val id: Long, val path: String, val kind: String, val size: Long)

private fun mediaCall(base: String, token: String, method: String, path: String): JSONObject {
    val c = FileApi.conn(Net.url(base, path), method, token)
    try {
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText())
    } finally {
        c.disconnect()
    }
}

private fun loadMedia(base: String, token: String): List<Media> {
    val array = mediaCall(base, token, "GET", "/api/media/list").getJSONArray("items")
    return (0 until array.length()).map {
        val o = array.getJSONObject(it)
        Media(o.getLong("id"), o.getString("path"), o.getString("kind"), o.getLong("size"))
    }
}

@Composable
fun MediaScreen(base: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var media by remember { mutableStateOf<List<Media>>(emptyList()) }
    var playing by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    BackHandler { if (playing != null) playing = null else onBack() }

    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = ""
            try {
                onOk(withContext(Dispatchers.IO) { work() })
            } catch (e: ApiException) {
                if (e.code == 401) {
                    token = null
                    playing = null
                }
                message = e.message ?: "Gagal"
            } catch (e: Exception) {
                message = e.message ?: "Server tidak terjangkau."
            } finally {
                busy = false
            }
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        NexAppBar(title = "Media", leading = NexIcon.BACK, onLeading = onBack)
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
                call({
                    val t = FileApi.login(base, password)
                    t to loadMedia(base, t)
                }) { (t, list) ->
                    token = t
                    media = list
                    password = ""
                }
            }) { Text("Masuk") }
            return@Column
        }

        playing?.let { url ->
            key(url) {
                AndroidView(
                    factory = { context ->
                        VideoView(context).apply {
                            val controls = MediaController(context)
                            controls.setAnchorView(this)
                            setMediaController(controls)
                            setOnPreparedListener { start() }
                            setOnErrorListener { _, _, _ ->
                                message = "Perangkat ini tidak bisa memutar file tersebut."
                                true
                            }
                            setVideoURI(Uri.parse(url))
                        }
                    },
                    onRelease = { it.stopPlayback() },
                    modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f),
                )
            }
            TextButton(onClick = { playing = null }) { Text("Tutup pemutar") }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(enabled = !busy, onClick = {
                call({
                    mediaCall(base, current, "POST", "/api/media/scan")
                    loadMedia(base, current)
                }) { media = it }
            }) { Text(if (busy) "Memproses..." else "Pindai ulang") }
        }
        if (media.isEmpty()) {
            Text("Belum ada media. Unggah lewat File Manager, lalu Pindai ulang.", color = NexColors.TextSecondary)
        }
        LazyColumn(modifier = Modifier.fillMaxWidth().weight(1f)) {
            items(media, key = { it.id }) { item ->
                Column(
                    modifier = Modifier.fillMaxWidth().clickable(enabled = !busy) {
                        if (Net.https) {
                            message = "Pemutar dalam aplikasi belum mendukung HTTPS. Putar lewat browser."
                        } else {
                            call({
                                mediaCall(base, current, "POST", "/api/media/ticket?id=${item.id}")
                                    .getString("url_path")
                            }) { playing = Net.url(base, it) }
                        }
                    }.padding(vertical = 10.dp),
                ) {
                    Text(item.path, color = NexColors.TextPrimary)
                    Text(
                        "${if (item.kind == "video") "Video" else "Audio"} · ${"%.1f".format(item.size / 1048576.0)} MB",
                        color = NexColors.TextSecondary,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
}
