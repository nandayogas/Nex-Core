package com.nex.vps

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import org.json.JSONObject

/** Satu situs dari /api/hosting/status. Semua nilai berasal dari backend, tidak ada yang dikarang. */
data class HostingSite(
    val name: String,
    val active: Boolean,
    val ready: Boolean,
    val domains: List<String>,
    val publicHost: String?,
    val scheme: String?,
    val visits: Long,
    val lastDeploy: String?,
)

data class HostingStatus(
    val serviceEnabled: Boolean,
    val listenerReachable: Boolean,
    val addr: String,
    val sites: List<HostingSite>,
)

/** Pemanggil status hosting publik. Dipanggil dari thread IO saja. */
object HostingStatusApi {
    fun fetch(base: String, token: String): HostingStatus {
        val c = FileApi.conn(Net.url(base, "/api/hosting/status"), "GET", token)
        try {
            if (c.responseCode !in 200..299) throw FileApi.errorOf(c)
            val root = JSONObject(c.inputStream.bufferedReader().readText())
            val listener = root.getJSONObject("listener")
            val arr = root.getJSONArray("sites")
            val sites = (0 until arr.length()).map { i ->
                val s = arr.getJSONObject(i)
                val domains = s.getJSONArray("domains")
                val pub = if (s.isNull("public")) null else s.getJSONObject("public")
                val deploy = if (s.isNull("last_deploy")) null else s.getJSONObject("last_deploy")
                HostingSite(
                    name = s.getString("name"),
                    active = s.getBoolean("active"),
                    ready = s.getBoolean("ready"),
                    domains = (0 until domains.length()).map { domains.getString(it) },
                    publicHost = pub?.getString("public_host"),
                    scheme = pub?.getString("scheme"),
                    visits = s.getLong("visits_logged"),
                    lastDeploy = deploy?.let { "${it.getString("status")}, ${it.getString("message")}" },
                )
            }
            return HostingStatus(
                serviceEnabled = root.getJSONObject("service").getBoolean("enabled"),
                listenerReachable = listener.getBoolean("reachable"),
                addr = listener.getString("addr"),
                sites = sites,
            )
        } finally {
            c.disconnect()
        }
    }
}

/**
 * Kartu status hosting publik Phase 1. Jelas menyebut bahwa akses dari internet belum tersedia,
 * karena Cloudflare Tunnel (Phase 2) belum dikerjakan.
 */
@Composable
fun HostingStatusCard(status: HostingStatus) {
    NexCard(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            "Hosting publik",
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleMedium,
        )
        Text(
            if (status.listenerReachable) {
                "Listener aktif di ${status.addr}"
            } else {
                "Listener tidak bisa dihubungi. Pastikan server RUNNING."
            },
            color = if (status.listenerReachable) NexColors.Online else NexColors.Danger,
            style = MaterialTheme.typography.bodySmall,
        )
        if (!status.serviceEnabled) {
            Text(
                "Layanan hosting dimatikan.",
                color = NexColors.Folder,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        Text(
            "Akses dari internet belum tersedia. Cloudflare Tunnel belum dikerjakan. Hostname publik di bawah hanya tersimpan, belum dipublikasikan.",
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
        status.sites.forEach { site ->
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(NexColors.SurfaceRow)
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(site.name, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleSmall)
                val readiness = when {
                    !site.active -> "Nonaktif"
                    site.domains.isEmpty() -> "Aktif, belum ada domain"
                    else -> "Siap, domain: ${site.domains.joinToString()}"
                }
                Text(readiness, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                Text(
                    site.publicHost?.let { "Hostname publik tersimpan: ${site.scheme}://$it" }
                        ?: "Hostname publik belum diatur",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
                Text(
                    "Kunjungan tercatat: ${site.visits} (dari log terbaru)",
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
                site.lastDeploy?.let {
                    Text("Deploy terakhir: $it", color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}
