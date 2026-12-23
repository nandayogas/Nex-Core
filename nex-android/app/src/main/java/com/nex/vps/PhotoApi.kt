package com.nex.vps

import java.io.File
import java.io.IOException
import java.io.InputStream
import org.json.JSONObject

data class Photo(val id: Long, val path: String, val sha256: String, val size: Long) {
    val name: String get() = path.substringAfterLast('/')
    val album: String get() = path.removePrefix("photos/").substringBefore('/')
}

data class PhotoVersion(val id: Long, val sha256: String, val size: Long, val createdMs: Long)

/** Klien untuk `/api/photo/*`. Dipanggil dari thread IO saja. */
object PhotoApi {
    private fun getJson(base: String, token: String, path: String): JSONObject {
        val c = FileApi.conn(Net.url(base, path), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            return JSONObject(c.inputStream.bufferedReader().readText())
        } finally {
            c.disconnect()
        }
    }

    fun list(base: String, token: String, album: String): List<Photo> {
        val arr = getJson(base, token, "/api/photo/list?limit=500&album=${FileApi.enc(album)}")
            .getJSONArray("items")
        return (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            Photo(o.getLong("id"), o.getString("path"), o.getString("sha256"), o.optLong("size"))
        }
    }

    fun versions(base: String, token: String, id: Long): List<PhotoVersion> {
        val arr = getJson(base, token, "/api/photo/versions?id=$id").getJSONArray("versions")
        return (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            PhotoVersion(o.getLong("id"), o.getString("sha256"), o.optLong("size"), o.optLong("created_ms"))
        }
    }

    fun restore(base: String, token: String, id: Long, version: Long) {
        val c = FileApi.conn(Net.url(base, "/api/photo/restore?id=$id&version=$version"), "POST", token)
        try {
            c.doOutput = true
            c.outputStream.close()
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
        } finally {
            c.disconnect()
        }
    }

    /** Mengunduh foto ke [target]. Ditulis ke file sementara dulu supaya cache tidak pernah setengah jadi. */
    fun download(base: String, token: String, id: Long, target: File) {
        val c = FileApi.conn(Net.url(base, "/api/photo/file?id=$id"), "GET", token)
        val part = File.createTempFile("photo", ".part", target.parentFile)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            c.inputStream.use { src -> part.outputStream().use { src.copyTo(it) } }
            if (!part.renameTo(target)) throw IOException("cache foto gagal ditulis")
        } finally {
            part.delete()
            c.disconnect()
        }
    }

    /** Mengembalikan status server: created, versioned, duplicate, atau unchanged. */
    fun upload(base: String, token: String, album: String, name: String, open: () -> InputStream?): String {
        val url = Net.url(base, "/api/photo/upload?album=${FileApi.enc(album)}&name=${FileApi.enc(name)}")
        val input = open() ?: throw IOException("foto tidak bisa dibuka")
        input.use { src ->
            val c = FileApi.conn(url, "POST", token)
            try {
                c.doOutput = true
                c.readTimeout = 60000
                c.setChunkedStreamingMode(64 * 1024)
                c.setRequestProperty("Content-Type", "application/octet-stream")
                c.outputStream.use { src.copyTo(it) }
                if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
                return JSONObject(c.inputStream.bufferedReader().readText()).getString("status")
            } finally {
                c.disconnect()
            }
        }
    }
}
