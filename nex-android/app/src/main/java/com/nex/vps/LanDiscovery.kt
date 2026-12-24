package com.nex.vps

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext

/**
 * Mengumumkan server lewat mDNS (`_http._tcp`, nama "NEX VPS") selama `active`.
 * Hanya pengumuman alamat; login tetap diperlukan.
 */
@Composable
fun LanDiscovery(active: Boolean, port: Int) {
    val context = LocalContext.current
    val name = Net.deviceName(context)
    DisposableEffect(active, port, name) {
        if (!active) return@DisposableEffect onDispose { }
        val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
        val scheme = if (Net.https) "https" else "http"
        // `_http._tcp` untuk browser, `_nex._tcp` untuk Device Hub di NEX lain.
        val registered = listOf("_$scheme._tcp.", "_nex._tcp.").mapNotNull { type ->
            val info = NsdServiceInfo().apply {
                serviceName = if (type == "_nex._tcp.") name else "NEX VPS"
                serviceType = type
                setPort(port)
                setAttribute("scheme", scheme)
            }
            val listener = object : NsdManager.RegistrationListener {
                override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
                    Log.i("NexLan", "terdaftar: ${serviceInfo.serviceName}")
                }
                override fun onRegistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                    Log.w("NexLan", "gagal daftar: $errorCode")
                }
                override fun onServiceUnregistered(serviceInfo: NsdServiceInfo) {}
                override fun onUnregistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {}
            }
            listener.takeIf {
                runCatching { nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, it) }.isSuccess
            }
        }
        onDispose {
            registered.forEach { runCatching { nsd.unregisterService(it) } }
        }
    }
}
