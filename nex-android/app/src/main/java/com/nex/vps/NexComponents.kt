package com.nex.vps

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors

/** Kartu gelap dengan sudut membulat dan garis tipis, sesuai sketsa. */
@Composable
fun NexCard(
    modifier: Modifier = Modifier,
    verticalArrangement: Arrangement.Vertical = Arrangement.Top,
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(NexColors.Surface)
            .border(1.dp, NexColors.Border, shape)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(16.dp),
        verticalArrangement = verticalArrangement,
        content = content,
    )
}

/** Label status server dan warnanya. Nilai diambil langsung dari engine. */
fun serverStateLabel(state: String): Pair<String, Color> = when (state) {
    "RUNNING" -> "Server Online" to NexColors.Online
    "STARTING" -> "Memulai..." to NexColors.Accent
    "STOPPING" -> "Menghentikan..." to NexColors.Accent
    "ERROR" -> "Error" to NexColors.Danger
    "STOPPED" -> "Server Berhenti" to NexColors.TextSecondary
    else -> "Tidak diketahui" to NexColors.TextSecondary
}

@Composable
fun StatusPill(label: String, color: Color) {
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(color.copy(alpha = 0.15f))
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(color))
        Text(label, color = color, style = MaterialTheme.typography.labelLarge)
    }
}

/** Ilustrasi tiga lapis server dengan gradasi ungu-cyan, seperti di sketsa. */
@Composable
fun ServerIllustration(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val layerH = size.height * 0.26f
        val gap = size.height * 0.08f
        val brush = Brush.horizontalGradient(listOf(NexColors.Primary, NexColors.Accent))
        for (i in 0 until 3) {
            drawRoundRect(
                brush = brush,
                topLeft = Offset(0f, i * (layerH + gap)),
                size = Size(size.width, layerH),
                cornerRadius = CornerRadius(layerH * 0.3f),
            )
        }
    }
}

/** Cincin pemakaian. percent null berarti data belum tersedia, cincin tetap kosong. */
@Composable
fun UsageRing(percent: Float?, centerText: String, modifier: Modifier = Modifier) {
    Box(modifier = modifier, contentAlignment = Alignment.Center) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val stroke = 12.dp.toPx()
            drawArc(
                color = NexColors.SurfaceRow,
                startAngle = -90f,
                sweepAngle = 360f,
                useCenter = false,
                style = Stroke(width = stroke),
            )
            if (percent != null) {
                drawArc(
                    color = NexColors.Accent,
                    startAngle = -90f,
                    sweepAngle = 360f * percent.coerceIn(0f, 1f),
                    useCenter = false,
                    style = Stroke(width = stroke, cap = StrokeCap.Round),
                )
            }
        }
        Text(centerText, color = NexColors.TextPrimary, style = MaterialTheme.typography.titleLarge)
    }
}

enum class NexTab(val label: String) {
    HOME("Home"),
    CLOUD("Cloud"),
    TOOLS("Tools"),
    NETWORK("Network"),
    SETTINGS("Settings"),
}

/** Bilah navigasi bawah. Tab aktif diberi latar ungu lembut. */
@Composable
fun NexBottomBar(selected: NexTab, onSelect: (NexTab) -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(NexColors.BackgroundDeep)
            .navigationBarsPadding()
            .padding(horizontal = 8.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        NexTab.values().forEach { tab ->
            val active = tab == selected
            Box(
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(12.dp))
                    .background(if (active) NexColors.Primary.copy(alpha = 0.25f) else Color.Transparent)
                    .clickable { onSelect(tab) }
                    .padding(vertical = 10.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    tab.label,
                    color = if (active) NexColors.PrimaryLight else NexColors.TextSecondary,
                    style = MaterialTheme.typography.labelMedium,
                )
            }
        }
    }
}
