package com.nex.vps

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs

/**
 * Satu titik sampel layar Dashboard. `cpu` dan `ram` dalam persen (0 sampai 100).
 * Nilai null berarti data belum tersedia pada saat itu dan tidak akan digambar sebagai garis.
 */
data class MonitorSample(val timeMs: Long, val cpu: Double?, val ram: Double?)

private data class RangeOption(val label: String, val windowMs: Long)

private val RANGE_OPTIONS = listOf(
    RangeOption("1m", 60_000L),
    RangeOption("5m", 300_000L),
    RangeOption("15m", 900_000L),
    RangeOption("1h", 3_600_000L),
    RangeOption("6h", 21_600_000L),
    RangeOption("24h", 86_400_000L),
)

private val TIME_SECONDS = SimpleDateFormat("HH:mm:ss", Locale.getDefault())
private val TIME_MINUTES = SimpleDateFormat("HH:mm", Locale.getDefault())

/**
 * Grafik CPU dan RAM dalam persen, dengan grid, sumbu, tooltip sentuh, dan pemilih rentang.
 *
 * Data hanya dari sampel yang dikumpulkan sejak layar ini dibuka. Jika rentang yang dipilih lebih
 * panjang dari data yang sudah terkumpul, grafik tetap menampilkan sumbu waktu penuh dan
 * keterangan di bawahnya menyebut berapa lama data sudah terkumpul. Tidak ada garis tiruan.
 * Jaringan ditampilkan sebagai nilai terkini karena satuannya berbeda dari persen.
 */
@Composable
fun LiveMonitoringChart(
    samples: List<MonitorSample>,
    netText: String,
    modifier: Modifier = Modifier,
) {
    var rangeIndex by remember { mutableIntStateOf(0) }
    var selectedTime by remember { mutableStateOf<Long?>(null) }
    val range = RANGE_OPTIONS[rangeIndex]
    val now = samples.lastOrNull()?.timeMs ?: System.currentTimeMillis()
    val start = now - range.windowMs
    val visible = samples.filter { it.timeMs >= start }
    val collectedMs = if (samples.size >= 2) samples.last().timeMs - samples.first().timeMs else 0L
    val latest = samples.lastOrNull()

    // Gesture membaca nilai terbaru tanpa me-restart pointerInput tiap sampel baru datang.
    val latestVisible by rememberUpdatedState(visible)
    val latestStart by rememberUpdatedState(start)
    val latestWindow by rememberUpdatedState(range.windowMs)

    val selectedSample = selectedTime?.let { t -> visible.firstOrNull { it.timeMs == t } }

    NexCard(modifier = modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Monitoring langsung",
            color = NexColors.TextPrimary,
            style = MaterialTheme.typography.titleMedium,
        )

        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.fillMaxWidth()) {
            RANGE_OPTIONS.forEachIndexed { i, option ->
                RangeChip(
                    label = option.label,
                    selected = i == rangeIndex,
                    modifier = Modifier.weight(1f),
                ) {
                    rangeIndex = i
                    selectedTime = null
                }
            }
        }

        Row(
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            LegendItem("CPU", latest?.cpu?.let { "%.1f%%".format(it) } ?: "—", NexColors.Online)
            LegendItem("RAM", latest?.ram?.let { "%.1f%%".format(it) } ?: "—", NexColors.Accent)
            LegendItem("Jaringan", netText, NexColors.PrimaryLight)
        }

        Row(modifier = Modifier.fillMaxWidth().height(160.dp)) {
            Column(
                modifier = Modifier.width(38.dp).fillMaxSize(),
                verticalArrangement = Arrangement.SpaceBetween,
                horizontalAlignment = Alignment.End,
            ) {
                listOf("100%", "75%", "50%", "25%", "0%").forEach {
                    Text(it, color = NexColors.TextSecondary, style = MaterialTheme.typography.labelSmall)
                }
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxSize()
                    .padding(start = 6.dp),
            ) {
                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .pointerInput(Unit) {
                            detectTapGestures { offset ->
                                selectedTime = nearestTime(
                                    latestVisible, latestStart, latestWindow, offset.x, size.width.toFloat(),
                                )
                            }
                        }
                        .pointerInput(Unit) {
                            detectDragGestures(
                                onDragStart = { offset ->
                                    selectedTime = nearestTime(
                                        latestVisible, latestStart, latestWindow, offset.x, size.width.toFloat(),
                                    )
                                },
                                onDrag = { change, _ ->
                                    selectedTime = nearestTime(
                                        latestVisible, latestStart, latestWindow,
                                        change.position.x, size.width.toFloat(),
                                    )
                                },
                            )
                        },
                ) {
                    drawGrid()
                    if (visible.size >= 2) {
                        drawSeries(visible, start, range.windowMs, NexColors.Online) { it.cpu }
                        drawSeries(visible, start, range.windowMs, NexColors.Accent) { it.ram }
                    }
                    selectedSample?.let { s ->
                        val x = size.width * ((s.timeMs - start).toFloat() / range.windowMs)
                        drawLine(
                            color = NexColors.TextSecondary,
                            start = Offset(x, 0f),
                            end = Offset(x, size.height),
                            strokeWidth = 1.dp.toPx(),
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 8f)),
                        )
                    }
                }

                if (samples.size < 2) {
                    CenterNote("Mengumpulkan sampel...")
                } else if (visible.size < 2) {
                    CenterNote("Belum ada data pada rentang ini.")
                }

                selectedSample?.let { s ->
                    Column(
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(4.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(NexColors.SurfaceRow)
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Text(
                            timeLabel(s.timeMs, range.windowMs),
                            color = NexColors.TextPrimary,
                            style = MaterialTheme.typography.labelSmall,
                        )
                        Text(
                            "CPU ${s.cpu?.let { "%.1f%%".format(it) } ?: "—"}",
                            color = NexColors.Online,
                            style = MaterialTheme.typography.labelSmall,
                        )
                        Text(
                            "RAM ${s.ram?.let { "%.1f%%".format(it) } ?: "—"}",
                            color = NexColors.Accent,
                            style = MaterialTheme.typography.labelSmall,
                        )
                    }
                }
            }
        }

        // Label sumbu waktu, lima titik merata dari awal sampai sekarang.
        Row(modifier = Modifier.fillMaxWidth().padding(start = 44.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            for (i in 0..4) {
                Text(
                    timeLabel(start + range.windowMs * i / 4, range.windowMs),
                    color = NexColors.TextSecondary,
                    style = MaterialTheme.typography.labelSmall,
                    textAlign = TextAlign.Center,
                )
            }
        }

        Text(
            if (collectedMs < range.windowMs) {
                "Data terkumpul ${formatSpan(collectedMs)}. Rentang ${range.label} belum terisi penuh."
            } else {
                "Rentang ${range.label} terisi penuh dari sampel yang dikumpulkan."
            },
            color = NexColors.TextSecondary,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun RangeChip(label: String, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) NexColors.Online else NexColors.SurfaceRow)
            .clickable(onClick = onClick)
            .padding(vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            color = if (selected) NexColors.BackgroundDeep else NexColors.TextSecondary,
            style = MaterialTheme.typography.labelMedium,
        )
    }
}

@Composable
private fun LegendItem(label: String, value: String, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(
            modifier = Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(color),
        )
        Text("$label $value", color = NexColors.TextSecondary, style = MaterialTheme.typography.labelSmall)
    }
}

@Composable
private fun CenterNote(text: String) {
    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Text(text, color = NexColors.TextSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

/** Garis grid horizontal di 0, 25, 50, 75, dan 100 persen, serta lima garis vertikal. */
private fun DrawScope.drawGrid() {
    val w = size.width
    val h = size.height
    val lineWidth = 1.dp.toPx()
    for (i in 0..4) {
        val y = h * i / 4f
        drawLine(color = NexColors.Border, start = Offset(0f, y), end = Offset(w, y), strokeWidth = lineWidth)
        val x = w * i / 4f
        drawLine(
            color = NexColors.Border.copy(alpha = 0.5f),
            start = Offset(x, 0f),
            end = Offset(x, h),
            strokeWidth = lineWidth,
        )
    }
}

/**
 * Menggambar satu seri sebagai garis lurus antar sampel. Sampel null memutus garis, jadi tidak
 * ada nilai yang diinterpolasi.
 */
private fun DrawScope.drawSeries(
    samples: List<MonitorSample>,
    start: Long,
    windowMs: Long,
    color: Color,
    value: (MonitorSample) -> Double?,
) {
    val path = Path()
    var pen = false
    for (s in samples) {
        val v = value(s)
        if (v == null) {
            pen = false
            continue
        }
        val x = size.width * ((s.timeMs - start).toFloat() / windowMs)
        val y = size.height * (1f - (v / 100.0).toFloat().coerceIn(0f, 1f))
        if (pen) {
            path.lineTo(x, y)
        } else {
            path.moveTo(x, y)
            pen = true
        }
    }
    drawPath(
        path = path,
        color = color,
        style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
    )
}

/** Waktu sampel yang paling dekat dengan posisi x di sumbu, atau null jika tidak ada sampel. */
private fun nearestTime(
    visible: List<MonitorSample>,
    start: Long,
    windowMs: Long,
    x: Float,
    width: Float,
): Long? {
    if (visible.isEmpty() || width <= 0f) return null
    val target = start + (x / width * windowMs).toLong()
    return visible.minByOrNull { abs(it.timeMs - target) }?.timeMs
}

private fun timeLabel(timeMs: Long, windowMs: Long): String {
    val fmt = if (windowMs <= 900_000L) TIME_SECONDS else TIME_MINUTES
    return fmt.format(Date(timeMs))
}

private fun formatSpan(ms: Long): String {
    val secs = ms / 1000
    return if (secs < 60) "$secs detik" else "${secs / 60} menit ${secs % 60} detik"
}
