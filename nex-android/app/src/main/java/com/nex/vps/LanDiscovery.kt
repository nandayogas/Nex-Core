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
    DisposableEffect(active, port) {
        if (!active) return@DisposableEffect onDispose { }
        val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
        val info = NsdServiceInfo().apply {
            serviceName = "NEX VPS"
            serviceType = if (Net.https) "_https._tcp." else "_http._tcp."
            setPort(port)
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
        val registered = runCatching {
            nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        }.isSuccess
        onDispose {
            if (registered) runCatching { nsd.unregisterService(listener) }
        }
    }
}
