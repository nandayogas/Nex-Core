package com.nex.vps.ui.theme

import androidx.compose.ui.graphics.Color

// Palet dasar NEX VPS, diambil dari mockup. Nilai ini perkiraan:
// cocokkan lagi dengan eyedropper dari desain final sebelum dipakai permanen.
object NexColors {
    val Background = Color(0xFF0D101D)      // latar utama, gelap
    val BackgroundDeep = Color(0xFF030811)  // latar paling gelap (header, layar penuh)
    val Surface = Color(0xFF131328)         // kartu dan panel
    val SurfaceRow = Color(0xFF252530)      // baris daftar file

    val Primary = Color(0xFF6821EA)         // tombol utama (Restart, Kelola)
    val PrimaryLight = Color(0xFF9D5CF8)    // tombol Upload dan aksen ringan

    val Online = Color(0xFF04A959)          // Start, status Online, Running
    val Danger = Color(0xFFE92548)          // Stop
    val Accent = Color(0xFF00BACA)          // cincin grafik, aksen cyan

    val TextPrimary = Color(0xFFF2F2F7)
    val TextSecondary = Color(0xFF9CA3AF)
}
