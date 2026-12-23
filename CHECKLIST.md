# NEX VPS — Checklist Fase (acuan: PRD)

`[x]` = ada di kode (audit zip GitHub terakhir, atau sudah kamu konfirmasi).
`[ ]` = belum ada, atau zip sudah dikirim tapi build-nya belum dikonfirmasi.

## Fase 1 — Fondasi
- [x] Proyek Android
- [x] Proyek Rust
- [x] Konfigurasi NDK
- [x] JNI bridge
- [x] Deteksi perangkat
- [x] UI dasar

## Fase 2 — Core server
- [x] Tokio runtime
- [x] Server HTTP Axum
- [x] WebSocket
- [x] Lifecycle (start, stop, restart, status)
- [x] Health endpoint
- [x] Log server

## Fase 3 — Dashboard web
- [x] Dashboard web statis (masih sederhana)
- [x] Login admin
- [x] Status server
- [x] API dashboard
- [x] Akses lewat LAN

## Fase 4 — Private cloud
- [x] Storage engine
- [x] File manager
- [x] Upload dan download
- [x] Operasi folder (buat, rename, hapus, salin)
- [x] Validasi path
- [ ] Preview dan filter jenis file (menunggu konfirmasi build)
- [ ] Sharing file

## Fase 5 — Web hosting
- [x] Hosting situs statis
- [x] Kelola situs (buat, aktif, nonaktif, hapus)
- [x] Port server
- [x] Hostname per situs (backend dan UI)
- [x] Log akses

## Fase 6 — Developer platform
- [x] Dokumentasi dan log request API
- [x] API token
- [x] Database (backend) dan tesnya
- [x] WebSocket echo dan uji endpoint
- [ ] Layar database di Android (menunggu konfirmasi build)
- [ ] Endpoint API kustom

## Fase 7 — Jaringan dan keamanan
- [x] Daftar koneksi aktif
- [x] Kelola sesi (lihat dan cabut)
- [ ] LAN discovery
- [x] Remote access aman lewat Tailscale (menunggu konfirmasi build)
- [ ] Otorisasi perangkat
- [ ] HTTPS
- [ ] Security Center di Android

## Fase 8 — Optimasi adaptif
- [ ] Optimasi RAM dan CPU
- [x] Pemantauan suhu dan mode hemat baterai (menunggu konfirmasi build)
- [x] Keandalan layanan latar belakang: pembaruan melambat di latar belakang dan kartu optimasi baterai (menunggu konfirmasi build)
- [ ] Optimasi RAM dan CPU: pembaruan adaptif sudah ada, profil nyata di perangkat belum
- [ ] Tes di banyak perangkat

## Fase 9 — Rilis (belum diaudit)
- [ ] Tes regresi, keamanan, dan performa
- [ ] Dokumentasi dan panduan instalasi
- [ ] APK rilis
- [ ] Panduan backup dan pemulihan

## Tambahan di luar daftar fase
- [ ] Dashboard: uptime (menunggu konfirmasi build)
- [ ] Dashboard: koneksi aktif (menunggu konfirmasi build)
- [ ] Menu hamburger (menunggu konfirmasi build)
