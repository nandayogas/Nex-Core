# HANDOFF: NEX HOME SERVER

Dokumen ini untuk siapa pun (manusia atau AI) yang melanjutkan pekerjaan.
Baca bagian ini dulu, lalu `docs/UPGRADE-IMPACT.md` untuk log per fase.

## Aturan kerja (dari PRD, wajib diikuti)

1. Fase dikerjakan berurutan. Jangan mulai fase berikutnya sebelum fase sebelumnya disetujui pemilik.
2. Setiap fase: build, tes, laporan file yang berubah, lalu tunggu persetujuan.
3. Tidak ada data dihapus, tidak ada reset database, tidak ada route lama yang diubah.
4. Tidak ada status palsu: service hanya "ok" kalau benar-benar diperiksa, dan fitur hanya dianggap selesai setelah tes lolos dan teruji di perangkat.
5. Migrasi database hanya aditif (`CREATE TABLE IF NOT EXISTS`).

## Lingkungan

- Kode Rust tidak bisa dikompilasi di sandbox AI (tidak ada `cargo`). Verifikasi kompilasi dan tes dilakukan CI (`.github/workflows/build.yml`) dan di Termux (`CARGO_BUILD_JOBS=1 cargo test`).
- Pemilik hanya punya Termux di HP. Build APK lewat GitHub Actions.

## Status (per akhir pengerjaan ini)

| Item | Status | Lokasi |
|---|---|---|
| Fase 1: sinkron versi Android 0.11.1 | Selesai (di kode) | `nex-android/app/build.gradle.kts` |
| Fase 1: rate limit per IP (60 per menit) untuk login, setup, redeem pairing | Selesai (di kode, belum CI) | `src/ratelimit.rs`, `src/http/mod.rs` (`rate_limit`) |
| Fase 1: verifikasi fitur lama di perangkat | Belum | - |
| Fase 2: `GET /api/dashboard/health` (ok, down, stopped per service) | Selesai (di kode, belum CI) | `src/http/mod.rs` (`dashboard_health`) |
| Fase 2: baterai dan suhu dari Android lewat JNI (`nativeSetDevicePower`) | Selesai (di kode, belum CI) | `src/jni_bridge.rs`, `src/monitor.rs`, `PowerPolicy.kt` |
| Fase 2: mode adaptif (normal, saving, critical) di engine, efeknya ke riwayat dan health, tampil di dashboard | Selesai (di kode, belum CI) | `src/monitor.rs` (`decide_mode`), `src/engine/mod.rs`, `src/http/mod.rs` (`dashboard_health`), `DashboardScreen.kt` (`ModeLine`) |
| Fase 2: `DashboardScreen.kt` memakai data backend | Selesai (di kode, belum CI). Riwayat RAM masih dari sampel aplikasi. | `DashboardScreen.kt`, `MainActivity.kt` |
| Fase 3 backend: search, analytics, move, link SQLite (hash token) | Selesai (di kode, belum CI). Tes HTTP di `tests/storage_http.rs` | `src/storage/mod.rs`, `src/shares.rs`, `src/http/mod.rs` |
| Fase 3: layar pindah file, analitik, pencarian di Android | Kode ditulis, belum dikompilasi dan belum diuji di perangkat | `StorageTools.kt`, `FileManagerScreen.kt` |
| Fase 3: storage eksternal dan izin per file | Upload dari SAF lewat pemilih berkas sudah ada. Folder SAF permanen belum. Izin per link hanya baca, sesuai keputusan 2 | `FileManagerScreen.kt` (`pickFile`) |
| Fase 4: layar foto, galeri, album di Android | Kode ditulis, belum dikompilasi dan belum diuji di perangkat | `PhotoScreen.kt`, `PhotoApi.kt` |
| Fase 4: WorkManager, MediaStore | Tidak dikerjakan. Impor manual memakai pemilih foto sistem. | - |
| Fase 4: dedup dua tahap (ukuran dan waktu dulu, hash bila cocok) | Belum | `src/photos.rs` |
| Fase 5: HubScreen, HubClient, layar kode pairing | Belum | - |
| Fase 5: browse `_nex._tcp` di LAN | Belum | `LanDiscovery.kt` hanya mengumumkan `_http._tcp` |
| Fase 6: media (folder `media/`, judul dari nama file, poster dan subtitle pendamping, tiket khusus sesi) | Kode direvisi, belum lolos CI | `src/media.rs`, `src/http/mod.rs`, `tests/media.rs` |
| Fase 7 sampai 12 | Belum dimulai. Fase 7 menunggu persetujuan Fase 6 | `docs/PHASE-7-PLAN.md` |

## Keputusan yang masih menunggu pemilik

Lihat bagian 3 di `docs/UPGRADE-IMPACT.md`. Usulan default yang belum disetujui:
1. Tabel `devices` tetap untuk klien. Registry hub memakai `hub_nodes`.
2. Health service di Fase 2 (sudah dikerjakan sebagian: cek listener dan database, belum mengubah state service).
3. Fase 3 sampai 5 diterima sebagai backend selesai, UI Android menyusul.
4. Dedup foto dengan cek ukuran dan waktu ubah dulu.

## Catatan teknis penting

- `ok` untuk service berbasis listener (Web Server, API Server, File Server, Website Hosting) berarti TCP connect ke alamat bind berhasil dalam 500 ms dan engine sedang Running. Ini bukan jaminan setiap route berfungsi.
- Rate limit disimpan di memori dan direset saat server berhenti. Batas ini dipakai bersama semua engine dalam satu proses. Tes di `tests/rate_limit.rs` memakai IP loopback yang sama, jadi urutan tes tidak boleh diubah sembarangan.
- Login lockout (5 salah, kunci 60 detik) tetap berlaku di `auth.rs`. Rate limit ini lapisan tambahan.
- Konflik nama tabel `devices` belum diselesaikan. Jangan membuat tabel lain dengan nama itu.

## Langkah berikutnya yang disarankan

1. Pastikan CI hijau untuk commit Fase 1 dan 2 (tab Actions).
2. Jalankan tes Rust di Termux: `cd nex-core && CARGO_BUILD_JOBS=1 cargo test`.
3. Uji Fase 2 Android di perangkat: baterai dan suhu tampil dan berubah saat dicas, serta fallback dari Android saat sysfs tidak bisa dibaca.
4. Setelah pemilik menyetujui, kerjakan Fase 3 UI, Fase 4, Fase 5.
