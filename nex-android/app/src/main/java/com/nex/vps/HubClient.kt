package com.nex.vps

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.X509Certificate
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager
import org.json.JSONObject

/** Kredensial satu NEX lain: token baca saja, dan sidik jari sertifikat bila HTTPS. */
data class HubSecret(val token: String, val fingerprint: String?)

/** Disimpan terenkripsi dengan kunci AES di Android Keystore. Backend tidak pernah menerima token. */
object HubSecrets {
    private const val PREFS = "nex_hub"
    private const val ALIAS = "nex_hub_key"

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        )
        return gen.generateKey()
    }

    fun save(context: Context, url: String, secret: HubSecret) {
        val plain = JSONObject().put("token", secret.token).put("fp", secret.fingerprint ?: "").toString()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        val packed = byteArrayOf(cipher.iv.size.toByte()) + cipher.iv + cipher.doFinal(plain.toByteArray())
        prefs(context).edit().putString(url, Base64.encodeToString(packed, Base64.NO_WRAP)).apply()
    }

    fun load(context: Context, url: String): HubSecret? = runCatching {
        val packed = Base64.decode(prefs(context).getString(url, null)!!, Base64.NO_WRAP)
        val ivLen = packed[0].toInt()
        val iv = packed.copyOfRange(1, 1 + ivLen)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            .apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv)) }
        val json = JSONObject(String(cipher.doFinal(packed.copyOfRange(1 + ivLen, packed.size))))
        HubSecret(json.getString("token"), json.getString("fp").ifEmpty { null })
    }.getOrNull()

    fun remove(context: Context, url: String) = prefs(context).edit().remove(url).apply()

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
}

/**
 * Panggilan ke NEX lain. Sertifikat buatan sendiri dipercaya hanya lewat sidik jari yang
 * sudah dicocokkan pengguna saat pairing.
 */
object HubClient {
    fun normalize(url: String): String {
        val trimmed = url.trim().trimEnd('/')
        return if (trimmed.contains("://")) trimmed else "http://$trimmed"
    }

    private fun fingerprintOf(cert: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(cert).joinToString(":") { "%02X".format(it) }

    /** Koneksi HTTPS yang hanya menerima sertifikat dengan sidik jari [expected]. */
    private fun pin(c: HttpsURLConnection, expected: String) {
        val trust = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) {
                throw java.security.cert.CertificateException("tidak dipakai")
            }
            override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                if (fingerprintOf(chain[0].encoded) != expected) {
                    throw java.security.cert.CertificateException("sidik jari sertifikat berubah")
                }
            }
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val ssl = SSLContext.getInstance("TLS")
        ssl.init(null, arrayOf<TrustManager>(trust), SecureRandom())
        c.sslSocketFactory = ssl.socketFactory
        c.hostnameVerifier = HostnameVerifier { _, session ->
            fingerprintOf(session.peerCertificates[0].encoded) == expected
        }
    }

    /** Membaca sidik jari sertifikat tanpa mengirim request apa pun. */
    fun readFingerprint(url: String): String {
        val parsed = URL(url)
        var seen: String? = null
        val capture = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) {
                throw java.security.cert.CertificateException("tidak dipakai")
            }
            override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                seen = fingerprintOf(chain[0].encoded)
                // Sengaja ditolak: handshake hanya untuk membaca sertifikat.
                throw java.security.cert.CertificateException("hanya membaca")
            }
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val ssl = SSLContext.getInstance("TLS")
        ssl.init(null, arrayOf<TrustManager>(capture), SecureRandom())
        try {
            java.net.Socket().use { raw ->
                raw.connect(java.net.InetSocketAddress(parsed.host, if (parsed.port > 0) parsed.port else 443), 5000)
                raw.soTimeout = 5000
                val tls = ssl.socketFactory.createSocket(raw, parsed.host, raw.port, true) as javax.net.ssl.SSLSocket
                tls.startHandshake()
            }
        } catch (e: javax.net.ssl.SSLException) {
            if (seen == null) throw e
        }
        return seen ?: throw IllegalStateException("sertifikat tidak terbaca")
    }

    private fun request(url: String, method: String, token: String?, fingerprint: String?): JSONObject {
        val c = URL(url).openConnection() as HttpURLConnection
        try {
            if (c is HttpsURLConnection) pin(c, checkNotNull(fingerprint) { "sidik jari belum dicocokkan" })
            c.requestMethod = method
            c.connectTimeout = 5000
            c.readTimeout = 5000
            c.instanceFollowRedirects = false
            if (token != null) c.setRequestProperty("Authorization", "Bearer $token")
            val code = c.responseCode
            val stream = if (code in 200..299) c.inputStream else c.errorStream
            val body = stream?.bufferedReader()?.use { it.readText() }.orEmpty()
            if (code !in 200..299) {
                val message = runCatching { JSONObject(body).optString("error") }.getOrDefault("")
                throw ApiException(code, message.ifEmpty { "HTTP $code" })
            }
            return JSONObject(body)
        } finally {
            c.disconnect()
        }
    }

    /** Menukar kode pairing 6 digit dengan token baca saja. */
    fun redeem(url: String, code: String, fingerprint: String?): String =
        request("$url/api/hub/pair/redeem?code=$code", "POST", null, fingerprint).getString("token")

    fun status(url: String, secret: HubSecret): JSONObject =
        request("$url/api/status", "GET", secret.token, secret.fingerprint)
}
