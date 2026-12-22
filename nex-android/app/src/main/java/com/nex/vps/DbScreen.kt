package com.nex.vps

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.json.JSONTokener

private fun dbCall(base: String, token: String, path: String, body: JSONObject? = null): JSONObject {
    val c = FileApi.conn("http://$base$path", if (body == null) "GET" else "POST", token)
    try {
        if (body != null) {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body.toString().toByteArray()) }
        }
        if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        return JSONObject(c.inputStream.bufferedReader().readText())
    } finally {
        c.disconnect()
    }
}

/** Teks yang berupa JSON disimpan sebagai JSON, selain itu sebagai string biasa. */
private fun parseValue(text: String): Any {
    val trimmed = text.trim()
    if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
        return JSONTokener(trimmed).nextValue()
    }
    return text
}

@Composable
fun DbScreen(base: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf("") }
    var collection by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    var value by remember { mutableStateOf("") }
    var collections by remember { mutableStateOf<List<String>>(emptyList()) }
    var items by remember { mutableStateOf<List<Pair<String, String>>>(emptyList()) }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    BackHandler { onBack() }

    fun <T> call(work: () -> T, onOk: (T) -> Unit) {
        scope.launch {
            busy = true
            message = ""
            try {
                onOk(withContext(Dispatchers.IO) { work() })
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

    /** Memuat daftar koleksi, dan isi koleksi yang sedang dipilih. */
    fun reload(t: String) {
        val name = collection.trim()
        call({
            val names = dbCall(base, t, "/api/db").getJSONArray("collections")
            val list = (0 until names.length()).map { names.getJSONObject(it).getString("name") }
            val rows = if (name.isEmpty()) {
                emptyList()
            } else {
                val arr = dbCall(base, t, "/api/db/items?collection=${FileApi.enc(name)}").getJSONArray("items")
                (0 until arr.length()).map {
                    val o = arr.getJSONObject(it)
                    o.getString("key") to o.get("value").toString()
                }
            }
            list to rows
        }) { (list, rows) ->
            collections = list
            items = rows
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        TextButton(onClick = onBack) { Text("Kembali") }
        Text("Database", color = NexColors.TextPrimary, style = MaterialTheme.typography.headlineMedium)
        message.takeIf { it.isNotEmpty() }?.let { Text(it, color = NexColors.Danger) }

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
                call({ FileApi.login(base, password) }) {
                    token = it
                    password = ""
                    reload(it)
                }
            }) { Text("Masuk") }
        } else {
            OutlinedTextField(collection, { collection = it }, label = { Text("Koleksi") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(key, { key = it }, label = { Text("Kunci") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(value, { value = it }, label = { Text("Nilai (teks atau JSON)") }, modifier = Modifier.fillMaxWidth())
            Button(enabled = !busy && collection.isNotBlank() && key.isNotBlank(), onClick = {
                val c = collection.trim()
                val k = key.trim()
                val v = value
                call({
                    dbCall(base, current, "/api/db/set", JSONObject().put("collection", c).put("key", k).put("value", parseValue(v)))
                }) { reload(current) }
            }) { Text("Simpan") }
            TextButton(enabled = !busy, onClick = { reload(current) }) { Text("Muat data") }

            collections.forEach { name ->
                TextButton(onClick = { collection = name; reload(current) }) { Text("Koleksi: $name") }
            }
            items.forEach { (k, v) ->
                NexCard {
                    Text(k, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleMedium)
                    Text(v, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                    TextButton(onClick = { key = k; value = v }) { Text("Ubah") }
                    TextButton(onClick = {
                        val c = collection.trim()
                        call({
                            dbCall(base, current, "/api/db/delete", JSONObject().put("collection", c).put("key", k))
                        }) { reload(current) }
                    }) { Text("Hapus", color = NexColors.Danger) }
                }
            }
        }
    }
}
