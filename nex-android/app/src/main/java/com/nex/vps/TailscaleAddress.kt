package com.nex.vps

import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.Collections

/**
 * Alamat IPv4 Tailscale perangkat. Tailscale memberi alamat dari rentang 100.64.0.0/10.
 * Alamat dicari dari IP interface, bukan dari nama interface, karena nama interface VPN
 * (tun0, tun1, dan sebagainya) berbeda di tiap perangkat.
 */
object TailscaleAddress {
    fun ipv4(): String? = try {
        val ifaces = NetworkInterface.getNetworkInterfaces() ?: return null
        Collections.list(ifaces)
            .filter { it.isUp && !it.isLoopback }
            .flatMap { Collections.list(it.inetAddresses) }
            .filterIsInstance<Inet4Address>()
            .firstOrNull { isTailscaleRange(it.address) }
            ?.hostAddress
    } catch (e: Exception) {
        null
    }

    /** Benar bila alamat berada di 100.64.0.0/10. */
    internal fun isTailscaleRange(bytes: ByteArray): Boolean =
        bytes.size == 4 &&
            (bytes[0].toInt() and 0xFF) == 100 &&
            (bytes[1].toInt() and 0xC0) == 64
}
