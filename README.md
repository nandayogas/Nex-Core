# NEX VPS

Server pribadi di HP Android, tanpa root. Aplikasi menjalankan server HTTP sendiri, sehingga file dan situs bisa diakses dari browser di jaringan Wi-Fi yang sama.

- `nex-core/`: engine Rust (server HTTP, API, log SQLite, JNI).
- `nex-android/`: aplikasi Android (Kotlin + Jetpack Compose).

Build dilakukan GitHub Actions setiap push ke `main`. Hasilnya ada di tab Actions:

- `nex-vps-debug-apk`: APK debug untuk tes.
- `nex-vps-release-apk`: APK rilis, ditandatangani dengan keystore dari secret repo. Kalau secret belum diisi, APK rilis tetap dibuat tanpa tanda tangan.

Arah pengembangan berikutnya (NEX HOME SERVER) dijelaskan di `docs/UPGRADE-IMPACT.md`.

## Status per fase

Sesuai PRD, fase dikerjakan berurutan. Status di bawah sesuai isi kode saat ini.

**Sudah ada**

- Fase 1, fondasi: project Android, engine Rust, JNI, deteksi perangkat (RAM, storage, baterai, suhu).
- Fase 2, server: Start, Stop, Restart; health check; WebSocket (snapshot tiap 2 detik); log tersimpan di SQLite.
- Fase 3, dashboard: login admin, status server, log, dan akses LAN lewat switch di aplikasi.
- Fase 4, sebagian: upload (dengan progress), unduh, buat folder, ganti nama, hapus, salin. Di Android, daftar file bisa diurutkan berdasarkan nama atau ukuran.
- Fase 5, sebagian: hosting situs statis di `/sites/`, aktifkan dan nonaktifkan situs, hapus situs, log akses situs.
- App Manager: lihat dan nyalakan atau matikan layanan.
- Developer Tools (Android): tab untuk menguji endpoint.
- Fase 6, sebagian: log 200 request terakhir, API token baca saja (bisa dicabut, maksimal 365 hari), dokumentasi API di `/api/docs`, database key-value di `/api/db`, dan WebSocket echo di `/api/ws/echo`.
- Fase 7, sebagian: kelola sesi (lihat dan cabut) serta daftar IP yang aktif di API.
- Network Center (Android): IP Wi-Fi perangkat, traffic hari ini, switch akses LAN, dan port server.
- Dashboard (Android): RAM, storage, jumlah core, dan kecepatan jaringan perangkat (dari TrafficStats).

**Keamanan yang sudah ada**

- Password admin disimpan sebagai hash argon2, tidak pernah plaintext.
- Lima kali salah password berturut-turut dari satu IP mengunci login dari IP itu selama 60 detik.
- Sesi berlaku 12 jam dan bisa dicabut lewat logout.
- Setup admin hanya bisa dilakukan dari perangkat server (loopback atau IP bind).
- Login, setup, dan redeem pairing dibatasi 60 permintaan per menit per IP (HTTP 429).
- Situs yang di-host berjalan di sandbox, jadi tidak bisa memakai `localStorage` atau cookie milik server.

- Fase 2, dashboard: CPU, RAM tersedia, tekanan, suhu, dan baterai dari engine. Health per layanan ada di `GET /api/dashboard/health` (ok, down, stopped). Data juga ada di `GET /api/dashboard/metrics` bersama riwayat 2 menit terakhir (di memori). Dashboard web menampilkan kartu ini dan grafik riwayat CPU. Suhu dan baterai hanya terisi jika sysfs bisa dibaca.
- Fase 3, backend storage: pencarian nama (`GET /api/storage/search`), analitik ukuran per folder (`GET /api/storage/analytics`), pindah file atau folder (`POST /api/storage/move`). Link sharing sekarang disimpan di database dan tetap ada setelah server berhenti. Link hanya untuk membaca, dan token hanya disimpan dalam bentuk hash.
- Fase 4, backend foto: unggah foto (`POST /api/photo/upload?album=&name=`) dengan cek tipe gambar, deteksi duplikat berdasarkan SHA-256, dan versi lama jika nama sama dengan isi berbeda (maksimal 3 versi). Ada daftar (`/api/photo/list`), unduhan (`/api/photo/file`), dan pemulihan versi (`/api/photo/restore`). Galeri di Android belum ada.
- Fase 5, backend jaringan: daftar NEX lain (`/api/hub/nodes`, hanya alamat dan nama, token tidak disimpan di server), pairing dengan kode 6 digit yang berlaku 2 menit (`/api/hub/pair`, lalu `/api/hub/pair/redeem` menghasilkan token baca saja), dan riwayat request per jam (`/api/network/history`, 7 hari). Layar hub dan penemuan di LAN di Android belum ada.
- Fase 8, sebagian: kebijakan daya (`PowerPolicy`) dan pembacaan RAM/CPU untuk penjaga tekanan memori di engine. Build ini tidak diuji di perangkat untuk CPU, karena `/proc/stat` bisa tidak terbaca dari sandbox aplikasi.
- Fase 9, sebagian: backup terenkripsi (ekspor dan impor, dilindungi password) di Settings > Backup dan pemulihan.

**Belum ada**

- Security Center di Android. Layarnya belum dibuat.
- Settings: profil admin dan pengaturan tampilan. Belum ada.
- Dashboard: CPU persen, uptime, dan koneksi aktif belum punya sumber data. Engine belum menyediakannya.
- Network Center: daftar perangkat yang terhubung. Belum ada sumber datanya.
- Fase 4: pencarian file, filter jenis file, preview, sharing, dan pindah file sebagai operasi terpisah.
- Fase 5: pengaturan port dan hostname per situs.
- Fase 6: endpoint kustom, serta layar database dan WebSocket di Android.
- Fase 7: HTTPS, remote access, otorisasi perangkat, dan layar monitoring di Android.
- Fase 8: perilaku adaptif (RAM, CPU, suhu, baterai).
- Fase 9: APK release, uji performa dan keamanan, panduan instalasi, dan backup.

## Catatan

- Build hanya untuk ARM64. Minimal Android 8.0 (API 26).
- Akses LAN masih HTTP dan belum terenkripsi. Pakai hanya di Wi-Fi rumah.
- Nomor versi ada di `nex-core/Cargo.toml` dan `nex-android/app/build.gradle.kts`. Keduanya belum disamakan.
- Folder `src/` di root repo sudah dihapus. Folder itu salinan lama yang tidak dipakai build.
- Keystore (`*.jks`) dan file base64-nya tidak boleh masuk repo. `.gitignore` sudah mengabaikannya.
- Lingkungan pengembangan tanpa `cargo` tidak bisa mengompilasi kode. Verifikasi kompilasi dilakukan CI.

## Struktur

- `nex-core/src/`: `auth`, `engine`, `http`, `storage`, `sites`, `services`, `logs`, `db`, `jni_bridge`.
- `nex-core/tests/`: tes Rust untuk auth, storage, upload, situs, layanan, dan WebSocket.
- `nex-android/app/src/main/java/com/nex/vps/`: layar (Dashboard, Cloud, Tools, Network, Settings, File Manager, App Manager, Web Hosting, Developer Tools) dan komponen pendukung.

## Build dan tes

Tes engine Rust:

    cd nex-core
    CARGO_BUILD_JOBS=1 cargo test

Build APK dilakukan otomatis oleh `.github/workflows/build.yml`.

## Status pengerjaan terakhir

Rincian lengkap, daftar yang belum dikerjakan, dan langkah berikutnya ada di `docs/HANDOFF.md`. Ringkasnya:

- Selesai di kode (belum diverifikasi CI dan perangkat): rate limit per IP, health per layanan, sinkron versi Android 0.11.1.
- Belum: pengiriman baterai dan suhu dari Android (JNI), layar Android untuk Fase 3 sampai 5, WorkManager dan galeri foto, browse NEX di LAN, dedup foto dua tahap.
- Fase 6 sampai 12 belum dimulai. Sesuai PRD, setiap fase menunggu persetujuan.
