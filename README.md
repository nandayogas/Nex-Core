# NEX VPS

Server pribadi di HP Android, tanpa root.

- `nex-core/`: engine Rust (server, API, SQLite, JNI)
- `nex-android/`: aplikasi Android (Compose)

APK debug dibuild GitHub Actions dan diunduh dari bagian Artifacts.

## Sudah selesai

- Phase 1, fondasi: project Android, engine Rust, JNI, deteksi perangkat.
- Phase 2, server: Start/Stop/Restart, health check, WebSocket, log.
- Phase 3, dashboard web versi dasar: login admin, status, log, akses LAN.
- Phase 4, sebagian: upload, unduh, buat folder, ganti nama, hapus. Pindah file baru lewat API.
- Phase 5, sebagian besar: hosting situs statis, aktif/nonaktif, log akses, pengaturan port.
- Lainnya: App Manager (nyala/mati layanan) dan penguji REST API.
- Keamanan: password di-hash, kunci login, setup admin hanya dari HP server, situs di-sandbox.

## Belum selesai

- Phase 4: copy, search, sort/filter, preview, sharing, progress upload, pindah file di aplikasi.
- Phase 5: pengaturan hostname.
- Phase 6: kelola endpoint dan database, tool WebSocket, API token, request log, dokumentasi API.
- Phase 7: HTTPS, remote access, device authorization, monitoring koneksi, kelola sesi.
- Phase 8: perilaku adaptif (RAM, CPU, suhu, baterai).
- Phase 9: APK release, uji performa dan keamanan, panduan instalasi dan backup.
- Dashboard aplikasi: CPU, uptime, koneksi aktif, dan network belum ada datanya.

## Catatan

- Build hanya ARM64, Android 8 ke atas.
- LAN masih HTTP (belum terenkripsi). Pakai di Wi-Fi rumah saja.
- Situs yang di-host tidak bisa memakai `localStorage` atau cookie.
