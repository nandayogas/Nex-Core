package com.nex.vps

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

/**
 * Modul yang punya layar nyata di aplikasi. Kuncinya dipetakan ke flag layar di MainActivity.
 * Automation, Intelligence, dan Recovery belum punya layar, jadi sengaja tidak ditampilkan.
 */
private data class QuickModule(val key: String, val label: String, val sub: String, val color: Color)

private val QUICK_MODULES = listOf(
    QuickModule("storage", "Storage", "File manager", NexColors.Folder),
    QuickModule("photo", "Photo Backup", "Galeri dan backup", NexColors.PrimaryLight),
    QuickModule("media", "Media", "Video dan musik", NexColors.Accent),
    QuickModule("network", "Network", "LAN dan hub", NexColors.Online),
    QuickModule("apps", "App Center", "Layanan server", NexColors.PrimaryLight),
    QuickModule("hosting", "Hosting", "Situs web", NexColors.Accent),
    QuickModule("security", "Security", "Akses dan token", NexColors.TextSecondary),
)

/** Grid akses cepat. `onOpen` menerima kunci modul, lalu pemanggilnya membuka layar yang sesuai. */
@Composable
fun QuickAccessPanel(onOpen: (String) -> Unit) {
    NexCard(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Akses cepat",
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleMedium,
        )
        QUICK_MODULES.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                pair.forEach { module ->
                    QuickTile(module, Modifier.weight(1f)) { onOpen(module.key) }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun QuickTile(module: QuickModule, modifier: Modifier, onClick: () -> Unit) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .background(NexColors.SurfaceRow)
            .clickable(onClick = onClick)
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(module.label, color = module.color, style = MaterialTheme.typography.titleSmall)
        Text(module.sub, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

/**
 * Badge hitungan error dan peringatan dari log yang sedang dimuat. Tidak bisa diklik,
 * karena belum ada layar notifikasi. Tanpa tombol palsu, sesuai PRD.
 */
@Composable
fun AlertBadge(errors: Int, warnings: Int) {
    val color = if (errors > 0) NexColors.Danger else NexColors.Folder
    val text = buildString {
        if (errors > 0) append("$errors error")
        if (errors > 0 && warnings > 0) append(" · ")
        if (warnings > 0) append("$warnings peringatan")
    }
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(12.dp))
            .background(color.copy(alpha = 0.18f))
            .padding(horizontal = 10.dp, vertical = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, color = color, style = MaterialTheme.typography.labelMedium)
    }
}
