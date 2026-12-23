# Rencana Fase 2: Dashboard dan Adaptive Core

Status: diterapkan. Menunggu verifikasi CI dan uji di perangkat.

## Yang sudah ada

- `StatusView` berisi state, uptime, jumlah klien aktif (5 menit terakhir), dan `resources` (RAM, CPU, tekanan).
- `monitor.rs` membaca `/proc/meminfo` dan `/proc/stat`, dengan `Pressure` Normal, Low, Critical.
- WebSocket mengirim snapshot tiap 2 detik.
- `PowerPolicy.kt` membaca baterai dan thermal status di Android.

## Kekurangan terhadap PRD Fase 2

1. Baterai dan suhu hanya ada di Android, tidak di `StatusView`. Dashboard web dan klien jarak jauh tidak bisa melihatnya.
2. Service health hanya flag database. `services.rs` tidak memeriksa apakah listener benar-benar hidup.
3. Tidak ada riwayat metrik. Dashboard hanya menampilkan nilai saat ini.
4. Dashboard web (`web/index.html`) belum menampilkan CPU, RAM, dan tekanan.
5. Tidak ada tindakan adaptif di sisi engine saat tekanan Critical. Hanya ada guard upload RAM.

## Rencana file per file

### nex-core

- `src/monitor.rs`: tambah pembacaan suhu (`/sys/class/thermal/`, jika bisa dibaca) dan baterai (`/sys/class/power_supply/`). Kolom kosong jika tidak bisa dibaca. Tambah test untuk parsing.
- `src/engine/mod.rs`: tambah field `battery` dan `thermal` di `StatusView`. Tambah ring buffer riwayat metrik 60 titik (sekitar 2 menit) di memori.
- `src/services.rs`: tambah `health` per service. Untuk WebServer dan ApiServer, cek listener hidup. Untuk Database, cek file SQLite bisa dibuka. Hasilnya `ok`, `down`, atau `unknown`.
- `src/http/mod.rs`: tambah `GET /api/dashboard/metrics` yang mengembalikan riwayat dan `GET /api/dashboard/health`. Route lama `/api/status` tidak diubah.
- `src/db.rs`: tidak ada tabel baru di Fase 2. Riwayat hanya di memori.
- `tests/dashboard.rs` (baru): tes endpoint metrik dan health dengan auth.
- `tests/services.rs`: tambah tes health.

### nex-android

- `ServerService.kt`: kirim baterai dan thermal ke engine lewat JNI saat service berjalan.
- `NativeBridge.kt` dan `jni_bridge.rs`: tambah fungsi `nativeSetDevicePower(battery, thermal)`. Tidak mengubah fungsi yang ada.
- `DashboardScreen.kt`: tampilkan baterai, suhu, dan status service dari backend.
- `PowerPolicy.kt`: jadikan sumber data utama untuk interval, dan kirim perubahan ke engine.

### web

- `nex-core/web/index.html`: tambah kartu CPU, RAM, tekanan, dan grafik riwayat sederhana (SVG, tanpa library eksternal).

### dokumen

- `README.md`: perbarui status Fase 2.
- `docs/UPGRADE-IMPACT.md`: tandai Fase 2 selesai setelah CI hijau.

## Di luar Fase 2

- Tidak ada perubahan database.
- Tidak ada perubahan route lama.
- Tindakan adaptif yang mengubah layanan (misalnya mematikan service saat Critical) tidak masuk Fase 2. Hanya peringatan di log dan status.

## Risiko

- Pembacaan `/sys` dan baterai sering diblokir di sandbox Android. Kolom kosong adalah perilaku yang diharapkan, bukan bug.
- Riwayat di memori hilang saat server berhenti. Ini disengaja untuk Fase 2.
- Tidak ada `cargo` di lingkungan ini. Setiap perubahan Rust diverifikasi CI.

## Pengujian yang diharapkan

- Tes Rust baru untuk parsing suhu dan baterai.
- Tes endpoint metrik dan health dengan dan tanpa auth.
- Build APK debug dan rilis lewat CI.
- Di perangkat: kartu baterai dan suhu terisi, dan status service berubah saat server dihentikan.
