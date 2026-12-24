# NEX HOME SERVER

Server pribadi di HP Android, tanpa root. Aplikasi menjalankan server HTTP sendiri, sehingga file dan situs bisa diakses dari browser di jaringan Wi-Fi yang sama.

Ini adalah upgrade dari aplikasi NEX CORE yang sudah ada. Bukan aplikasi baru, dan kode, fitur, database, serta API lama tidak boleh dihapus. Acuan lengkapnya ada di [`docs/PRD.md`](docs/PRD.md).

- `nex-core/`: engine Rust (server HTTP, API, log SQLite, JNI).
- `nex-android/`: aplikasi Android (Kotlin + Jetpack Compose).

## Dokumen penting

- [`docs/PRD.md`](docs/PRD.md): PRD lengkap, 12 fase. Sumber acuan utama.
- [`CHECKLIST.md`](CHECKLIST.md): status setiap fase menurut PRD.
- [`docs/HANDOFF.md`](docs/HANDOFF.md): aturan kerja, status terakhir, dan langkah berikutnya. Baca ini dulu sebelum mengerjakan apa pun.
- [`docs/UPGRADE-IMPACT.md`](docs/UPGRADE-IMPACT.md): log perubahan per fase.

## Build

Build dilakukan GitHub Actions setiap push ke `main`. Hasilnya ada di tab Actions:

- `nex-vps-debug-apk`: APK debug untuk tes.
- `nex-vps-release-apk`: APK rilis, ditandatangani dengan keystore dari secret repo. Kalau secret belum diisi, APK rilis tetap dibuat tanpa tanda tangan.

Build hanya untuk ARM64, minimal Android 8.0 (API 26).

Tes engine Rust:

    cd nex-core
    CARGO_BUILD_JOBS=1 cargo test

Lingkungan pengembangan tanpa `cargo` tidak bisa mengompilasi kode. Verifikasi kompilasi dilakukan CI.

## Status per fase

Penomoran mengikuti PRD. Rincian per item ada di `CHECKLIST.md`.

| Fase PRD | Status | Ringkasan |
|---|---|---|
| 1. Audit & Stabilization | Sebagian | Audit, rate limit, versi disamakan, signing dan CI hijau. Verifikasi di perangkat belum. |
| 2. Dashboard & Adaptive Core | Sebagian | Baterai, suhu, riwayat metrik, mode adaptif, health per layanan. Dashboard Android belum penuh. |
| 3. Advanced NAS & Storage | Sebagian | Pencarian, analitik, pindah file, link sharing di database. Layar Android belum diuji. |
| 4. Photo Backup & Recovery | Sebagian | Unggah foto, dedup SHA-256, versi, restore, backup terenkripsi. Dedup dua tahap dan backup otomatis belum. |
| 5. Network & Device Hub | Sebagian | Hub backend, pairing, riwayat request, akses Tailscale. Layar hub dan penemuan LAN belum. |
| 6. Media Server | Kode direvisi | Pemindaian `media/`, streaming Range, poster, subtitle. Belum lolos CI. |
| 7. App Center & Service Runtime | Selesai | `/api/apps` dengan status dari pemeriksaan nyata. Install, uninstall, start, stop, restart. Layar Android belum diubah. |
| 8. Home Automation | Backend selesai, belum lolos CI | Penjadwal, backup terjadwal, webhook. Layar Android belum. |
| 9. Security Center | Sebagian | Login lockout, sesi, rate limit, API token. Security Center Android, audit log, HTTPS belum. |
| 10. Advanced Hosting | Backend selesai, belum diuji | Situs statis, banyak domain, reverse proxy ke localhost, deploy manual dari GitHub (ZIP). UI Android belum. |
| 11. Local AI Intelligence | Belum | |
| 12. Production Release | Sebagian | Build dan signing di CI. Tes regresi, dokumentasi instalasi, dan panduan backup belum. |

Fase dikerjakan berurutan, dan setiap fase menunggu persetujuan pemilik.

## Fitur yang sudah ada

**Server dan Android**

- Start, Stop, dan Restart dari aplikasi. Foreground service dengan notifikasi.
- Log server tersimpan di SQLite. Riwayat tetap ada setelah server dimulai ulang.
- WebSocket dengan snapshot setiap 2 detik.
- Dashboard web: login, status, kartu CPU, RAM, tekanan, suhu, baterai, dan grafik riwayat CPU.
- File Manager: upload dengan progress, unduh, buat folder, ganti nama, hapus, salin, dan urutkan.
- Hosting situs statis di `/sites/`, aktifkan dan nonaktifkan, hapus, log akses.
- App Manager: lihat dan nyalakan atau matikan layanan.
- Network Center: IP Wi-Fi, traffic hari ini, akses LAN, port server, dan akses Tailscale.
- Developer Tools: tab untuk menguji endpoint.
- Aplikasi (`/api/apps`): status dari pemeriksaan nyata, dan install, uninstall, start, stop, restart. Aplikasi inti tidak bisa dilepas.
- Settings > Backup: ekspor dan impor backup terenkripsi.

**API (ringkasan)**

- Publik: `/api/health`, `/api/auth/state`, `/api/auth/setup`, `/api/auth/login`, `/api/auth/logout`, `/sites/*`.
- Butuh token: `/api/status`, `/api/logs`, `/api/storage`, `/api/files/*`, `/api/sites/*`, `/api/services*`, `/api/db/*`, `/api/sessions/*`, `/api/clients`, `/api/requests`, `/api/docs`, `/api/tokens*`, `/api/ws`.
- Dashboard: `/api/dashboard/metrics`, `/api/dashboard/health`.
- Storage: `/api/storage/search`, `/api/storage/analytics`, `/api/storage/move`.
- Foto: `/api/photo/upload`, `/api/photo/list`, `/api/photo/file`, `/api/photo/versions`, `/api/photo/restore`.
- Hub: `/api/hub/nodes`, `/api/hub/pair`, `/api/hub/pair/redeem`.
- Jaringan: `/api/network/history`.
- Media: `/api/media/list`, `/api/media/scan`, `/api/media/ticket`, `/api/media/stream`, `/api/media/poster`, `/api/media/subtitle`.

Daftar lengkap ada di `GET /api/docs`.

API token (`nex_...`) hanya bisa dipakai untuk endpoint GET yang butuh token, dan tidak bisa membuat tiket media.

## Keamanan

- Password admin disimpan sebagai hash argon2, tidak pernah plaintext.
- Lima kali salah password berturut-turut dari satu IP mengunci login dari IP itu selama 60 detik.
- Sesi berlaku 12 jam dan bisa dicabut.
- Setup admin hanya bisa dilakukan dari perangkat server (loopback atau IP bind).
- Login, setup, dan redeem pairing dibatasi 60 permintaan per menit per IP (HTTP 429).
- Situs yang di-host berjalan di sandbox, jadi tidak bisa memakai `localStorage` atau cookie milik server.
- Akses LAN masih HTTP dan belum terenkripsi. Pakai hanya di Wi-Fi rumah.
- Aplikasi memakai HTTP cleartext (`usesCleartextTraffic`), karena server berjalan tanpa TLS.

## Catatan

- Nomor versi di `nex-core/Cargo.toml` dan `nex-android/app/build.gradle.kts` sudah sama, yaitu 0.11.1.
- Folder `src/` di root repo sudah dihapus. Folder itu salinan lama yang tidak dipakai build.
- Keystore (`*.jks`) dan file base64-nya tidak boleh masuk repo. `.gitignore` sudah mengabaikannya.
- Tabel `devices` dipakai untuk klien. Registry hub memakai `hub_nodes`. Jangan membuat tabel lain dengan nama `devices`.

## Struktur

- `nex-core/src/`: `auth`, `backup`, `connections`, `engine`, `hub`, `http`, `logs`, `media`, `monitor`, `pairing`, `photos`, `ratelimit`, `services`, `shares`, `sites`, `storage`, `tls`, `db`, `jni_bridge`.
- `nex-core/tests/`: tes Rust untuk auth, storage, upload, situs, layanan, media, foto, hub, dan WebSocket.
- `nex-android/app/src/main/java/com/nex/vps/`: layar (Dashboard, Cloud, Tools, Network, Settings, File Manager, App Manager, Web Hosting, Developer Tools, Photo, Media, Hub) dan komponen pendukung.
