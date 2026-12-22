package com.nex.vps.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable

// Tema gelap NEX VPS. Semua warna berasal dari NexColors.
private val NexDarkColors = darkColorScheme(
    primary = NexColors.Primary,
    onPrimary = NexColors.TextPrimary,
    primaryContainer = NexColors.Primary,
    onPrimaryContainer = NexColors.TextPrimary,
    secondary = NexColors.Accent,
    onSecondary = NexColors.BackgroundDeep,
    tertiary = NexColors.Online,
    onTertiary = NexColors.TextPrimary,
    background = NexColors.Background,
    onBackground = NexColors.TextPrimary,
    surface = NexColors.Surface,
    onSurface = NexColors.TextPrimary,
    surfaceVariant = NexColors.SurfaceRow,
    onSurfaceVariant = NexColors.TextSecondary,
    error = NexColors.Danger,
    onError = NexColors.TextPrimary,
)

@Composable
fun NexTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = NexDarkColors, content = content)
}
