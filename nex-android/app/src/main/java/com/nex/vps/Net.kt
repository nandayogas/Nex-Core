package com.nex.vps

import android.content.Context
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import java.security.cert.Certificate
import java.security.cert.CertificateFactory
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManagerFactory

/**
 * Satu pintu untuk semua koneksi aplikasi ke server lokal.
 * Saat HTTPS aktif, hanya sertifikat milik server ini (filesDir/tls/cert.pem) yang dipercaya.
 */
object Net {
    private const val PREFS = "nex_net"
    private const val KEY_HTTPS = "https"

    /** Skema server yang sedang berjalan. Diisi ServerService setelah start berhasil. */
    @Volatile var https: Boolean = false

    @Volatile private var tlsDir: File? = null

    fun init(context: Context) {
        tlsDir = File(context.filesDir, "tls")
    }

    /** Pilihan pengguna; berlaku saat server dijalankan berikutnya. */
    fun wantsHttps(context: Context): Boolean =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY_HTTPS, false)

    fun setWantsHttps(context: Context, enabled: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean(KEY_HTTPS, enabled).apply()
    }

    /** Nama HP ini seperti yang terlihat oleh NEX lain di Wi-Fi. */
    fun deviceName(context: Context): String =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("device_name", null)
            ?: "NEX ${android.os.Build.MODEL}"

    fun setDeviceName(context: Context, name: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("device_name", name.trim().ifEmpty { null }).apply()
    }

    fun fingerprint(): String? =
        tlsDir?.let { File(it, "fingerprint.txt") }?.takeIf { it.exists() }?.readText()?.trim()

    fun url(hostPort: String, path: String = ""): String =
        "${if (https) "https" else "http"}://$hostPort$path"

    fun open(url: String): HttpURLConnection {
        val c = URL(url).openConnection() as HttpURLConnection
        if (c is HttpsURLConnection) pin(c)
        return c
    }

    private fun pin(c: HttpsURLConnection) {
        val file = File(checkNotNull(tlsDir) { "Net belum diinisialisasi" }, "cert.pem")
        val cert: Certificate = file.inputStream().use {
            CertificateFactory.getInstance("X.509").generateCertificate(it)
        }
        val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, null)
            setCertificateEntry("nex", cert)
        }
        val trust = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
        trust.init(store)
        val ssl = SSLContext.getInstance("TLS")
        ssl.init(null, trust.trustManagers, null)
        c.sslSocketFactory = ssl.socketFactory
        // Alamat LAN tidak tercantum di sertifikat, jadi identitas dicek lewat sertifikatnya sendiri.
        c.hostnameVerifier = HostnameVerifier { _, session ->
            session.peerCertificates.firstOrNull() == cert
        }
    }
}
