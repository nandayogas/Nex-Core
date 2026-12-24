# Rencana Fase 6: Media Server (revisi)

Status: kode direvisi. Belum lolos CI, karena kompilasi tidak bisa dijalankan di sandbox.

## Perubahan dari rencana awal

| Rencana | Hasil |
|---|---|
| Pemindaian folder `media/` | Dilakukan. Folder dibuat otomatis jika belum ada. |
| Metadata dari nama file | Judul dan tahun. Durasi belum (perlu header file atau pustaka tambahan). |
| Poster manual | Lewat file pendamping `.jpg/.jpeg/.png/.webp`, tanpa endpoint unggah. |
| Subtitle SRT ke WebVTT | Dilakukan saat disajikan. File asli tidak diubah. |
| Tiket stream | Dibatasi ke sesi login. Tiket API token ditolak dengan 403. |
| Tiket di log | Aman. Logger tidak mencatat query string. Risiko di riwayat browser didokumentasikan. |

## Yang tetap di luar fase ini

- Pengambilan metadata dan poster dari internet.
- Transcoding.
- DLNA dan Chromecast.
- Pemutar Android. Pemutaran hanya lewat browser.

## Verifikasi yang harus lolos di CI

- `cargo test --lib media`: `parse_title`, `srt_to_vtt`, `poster_mime`, migrasi kolom pada database lama.
- `cargo test --test media`: pemindaian, judul dan pencarian, stream dengan Range, poster, subtitle, dan pencabutan tiket saat logout.
- Tes lama (`services`, `storage`, `photos`, `hub`) tidak berubah dan harus tetap lulus.
