package com.nex.vps

import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.Collections

/**
 * Alamat IPv4 Wi-Fi perangkat. Server LAN hanya di-bind ke alamat ini,
 * bukan 0.0.0.0, supaya jaringan seluler tidak ikut terbuka.
 */
object LanAddress {
    fun wifiIpv4(): String? {
        return try {
            val ifaces = NetworkInterface.getNetworkInterfaces() ?: return null
            Collections.list(ifaces)
                .filter { it.isUp && !it.isLoopback && it.name.startsWith("wlan") }
                .flatMap { Collections.list(it.inetAddresses) }
                .firstOrNull { it is Inet4Address && !it.isLoopbackAddress }
                ?.hostAddress
        } catch (e: Exception) {
            null
        }
    }
}
