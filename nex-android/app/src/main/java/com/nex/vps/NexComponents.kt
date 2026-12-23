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
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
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

/**
 * Ilustrasi tiga unit server dengan lampu status dan cahaya ungu di belakangnya, seperti di sketsa.
 * Lampu hijau saat [active], abu-abu saat server mati.
 */
@Composable
fun ServerIllustration(modifier: Modifier = Modifier, active: Boolean = true) {
    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val center = Offset(w / 2f, h / 2f)
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(NexColors.Primary.copy(alpha = 0.45f), Color.Transparent),
                center = center,
                radius = w / 2f,
            ),
            radius = w / 2f,
            center = center,
        )
        val unitH = h * 0.22f
        val gap = h * 0.06f
        val top = (h - (3 * unitH + 2 * gap)) / 2f
        val brush = Brush.horizontalGradient(listOf(NexColors.Primary, NexColors.Accent))
        for (i in 0 until 3) {
            val y = top + i * (unitH + gap)
            drawRoundRect(
                brush = brush,
                topLeft = Offset(w * 0.18f, y),
                size = Size(w * 0.64f, unitH),
                cornerRadius = CornerRadius(unitH * 0.28f),
            )
            drawRoundRect(
                color = NexColors.BackgroundDeep,
                topLeft = Offset(w * 0.22f, y + unitH * 0.36f),
                size = Size(w * 0.40f, unitH * 0.28f),
                cornerRadius = CornerRadius(unitH * 0.14f),
            )
            drawCircle(
                color = if (active) NexColors.Online else NexColors.TextSecondary,
                radius = unitH * 0.12f,
                center = Offset(w * 0.74f, y + unitH * 0.5f),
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

/** Grafik garis kecil. [maxValue] null berarti skala mengikuti nilai terbesar. */
@Composable
fun Sparkline(
    values: List<Double>,
    color: Color,
    modifier: Modifier = Modifier,
    maxValue: Double? = null,
) {
    Canvas(modifier = modifier) {
        if (values.size < 2) return@Canvas
        val top = maxValue ?: (values.maxOrNull() ?: 1.0).coerceAtLeast(1e-9)
        val step = size.width / (values.size - 1)
        val path = Path()
        values.forEachIndexed { i, v ->
            val fraction = (v / top).coerceIn(0.0, 1.0).toFloat()
            val x = i * step
            val y = size.height - fraction * size.height
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        drawPath(
            path = path,
            color = color,
            style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
    }
}

/** Ikon garis sederhana yang digambar sendiri, tanpa library ikon tambahan. */
enum class NexIcon {
    HAMBURGER, HOME, CLOUD, TOOLS, NETWORK, SETTINGS, FOLDER, FILE, SHIELD,
    CHEVRON, KEBAB, PLUS, UPLOAD, SORT, SEARCH, BACK, CODE,
}

@Composable
fun NexIconView(icon: NexIcon, tint: Color, modifier: Modifier = Modifier.size(22.dp)) {
    Canvas(modifier = modifier) { drawNexIcon(icon, tint) }
}

private fun DrawScope.drawNexIcon(icon: NexIcon, tint: Color) {
    // Semua koordinat ditulis dalam kotak 24x24, lalu diskalakan ke ukuran kanvas.
    val k = size.minDimension / 24f
    fun p(x: Float, y: Float) = Offset(x * k, y * k)
    val stroke = Stroke(width = 2f * k, cap = StrokeCap.Round, join = StrokeJoin.Round)
    fun line(x1: Float, y1: Float, x2: Float, y2: Float) {
        drawLine(tint, p(x1, y1), p(x2, y2), strokeWidth = 2f * k, cap = StrokeCap.Round)
    }
    fun poly(color: Color, vararg pts: Float, close: Boolean = false, filled: Boolean = false) {
        val path = Path()
        var i = 0
        while (i + 1 < pts.size) {
            val o = p(pts[i], pts[i + 1])
            if (i == 0) path.moveTo(o.x, o.y) else path.lineTo(o.x, o.y)
            i += 2
        }
        if (close) path.close()
        if (filled) drawPath(path, color) else drawPath(path, color, style = stroke)
    }

    when (icon) {
        NexIcon.HAMBURGER -> {
            line(4f, 6f, 20f, 6f)
            line(4f, 12f, 20f, 12f)
            line(4f, 18f, 20f, 18f)
        }
        NexIcon.HOME -> {
            poly(tint, 3f, 11f, 12f, 3f, 21f, 11f)
            poly(tint, 5f, 10f, 5f, 20f, 19f, 20f, 19f, 10f)
            poly(tint, 10f, 20f, 10f, 14f, 14f, 14f, 14f, 20f)
        }
        NexIcon.CLOUD -> poly(
            tint, 7f, 18f, 17f, 18f, 20f, 15f, 17f, 11f, 15f, 9f, 12f, 7f, 9f, 9f, 7f, 12f, 5f, 14f,
            close = true
        )
        NexIcon.TOOLS -> {
            drawCircle(tint, 4f * k, p(16f, 8f), style = stroke)
            line(13f, 11f, 4f, 20f)
        }
        NexIcon.NETWORK -> {
            drawCircle(tint, 9f * k, p(12f, 12f), style = stroke)
            line(3f, 12f, 21f, 12f)
            drawOval(tint, topLeft = p(7.5f, 3f), size = Size(9f * k, 18f * k), style = stroke)
        }
        NexIcon.SETTINGS -> {
            drawCircle(tint, 8f * k, p(12f, 12f), style = stroke)
            drawCircle(tint, 3f * k, p(12f, 12f))
        }
        NexIcon.FOLDER -> poly(
            tint, 3f, 7f, 9f, 7f, 11f, 9f, 21f, 9f, 21f, 19f, 3f, 19f,
            close = true, filled = true
        )
        NexIcon.FILE -> {
            poly(tint, 6f, 3f, 14f, 3f, 19f, 8f, 19f, 21f, 6f, 21f, close = true)
            line(9f, 13f, 16f, 13f)
            line(9f, 17f, 16f, 17f)
        }
        NexIcon.SHIELD -> {
            poly(tint, 12f, 3f, 20f, 6f, 20f, 12f, 18f, 17f, 12f, 21f, 6f, 17f, 4f, 12f, 4f, 6f, close = true)
            poly(tint, 8.5f, 12f, 11f, 14.5f, 15.5f, 10f)
        }
        NexIcon.CHEVRON -> poly(tint, 9f, 6f, 15f, 12f, 9f, 18f)
        NexIcon.KEBAB -> {
            drawCircle(tint, 1.8f * k, p(12f, 5f))
            drawCircle(tint, 1.8f * k, p(12f, 12f))
            drawCircle(tint, 1.8f * k, p(12f, 19f))
        }
        NexIcon.PLUS -> {
            line(12f, 5f, 12f, 19f)
            line(5f, 12f, 19f, 12f)
        }
        NexIcon.UPLOAD -> {
            line(12f, 15f, 12f, 4f)
            poly(tint, 7f, 9f, 12f, 4f, 17f, 9f)
            poly(tint, 4f, 16f, 4f, 20f, 20f, 20f, 20f, 16f)
        }
        NexIcon.SORT -> {
            line(7f, 4f, 7f, 20f)
            poly(tint, 4f, 17f, 7f, 20f, 10f, 17f)
            line(17f, 20f, 17f, 4f)
            poly(tint, 14f, 7f, 17f, 4f, 20f, 7f)
        }
        NexIcon.SEARCH -> {
            drawCircle(tint, 6.5f * k, p(10.5f, 10.5f), style = stroke)
            line(15.5f, 15.5f, 20f, 20f)
        }
        NexIcon.BACK -> poly(tint, 15f, 6f, 9f, 12f, 15f, 18f)
        NexIcon.CODE -> {
            poly(tint, 9f, 7f, 4f, 12f, 9f, 17f)
            poly(tint, 15f, 7f, 20f, 12f, 15f, 17f)
        }
    }
}

/** Pilihan kecil berbentuk kapsul. Tab dan filter memakai komponen ini. */
@Composable
fun NexChip(label: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(if (selected) NexColors.Primary.copy(alpha = 0.30f) else NexColors.SurfaceRow)
            .border(
                1.dp,
                if (selected) NexColors.Primary else NexColors.Border,
                RoundedCornerShape(50),
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            color = if (selected) NexColors.PrimaryLight else NexColors.TextSecondary,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}

/** Bilah atas: ikon kiri (menu atau kembali), judul, dan aksi opsional di kanan. */
@Composable
fun NexAppBar(
    title: String,
    leading: NexIcon,
    onLeading: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(12.dp))
                .clickable(onClick = onLeading),
            contentAlignment = Alignment.Center,
        ) {
            NexIconView(leading, NexColors.TextPrimary, Modifier.size(22.dp))
        }
        Spacer(Modifier.width(10.dp))
        Text(
            title,
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.weight(1f),
        )
        trailing?.invoke()
    }
}

enum class NexTab(val label: String) {
    HOME("Home"),
    CLOUD("Cloud"),
    TOOLS("Tools"),
    NETWORK("Network"),
    SETTINGS("Settings"),
}

/** Bilah navigasi bawah dengan ikon. Tab aktif diberi latar ungu lembut. */
@Composable
fun NexBottomBar(selected: NexTab, onSelect: (NexTab) -> Unit) {
    val icons = mapOf(
        NexTab.HOME to NexIcon.HOME,
        NexTab.CLOUD to NexIcon.CLOUD,
        NexTab.TOOLS to NexIcon.TOOLS,
        NexTab.NETWORK to NexIcon.NETWORK,
        NexTab.SETTINGS to NexIcon.SETTINGS,
    )
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(NexColors.BackgroundDeep)
            .navigationBarsPadding()
            .padding(horizontal = 6.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        NexTab.values().forEach { tab ->
            val active = tab == selected
            val tint = if (active) NexColors.PrimaryLight else NexColors.TextSecondary
            Column(
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(14.dp))
                    .background(if (active) NexColors.Primary.copy(alpha = 0.22f) else Color.Transparent)
                    .clickable { onSelect(tab) }
                    .padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                NexIconView(icons.getValue(tab), tint, Modifier.size(22.dp))
                Text(tab.label, color = tint, style = MaterialTheme.typography.labelMedium)
            }
        }
    }
}
