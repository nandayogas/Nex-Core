# NEX HOME SERVER: Checklist Fase (acuan: `docs/PRD.md`)

Penomoran fase mengikuti PRD. Penomoran lama di dokumen sebelumnya tidak dipakai lagi. Pemetaannya ada di bagian akhir.

Legenda:

- `[x]` selesai menurut Definition of Done PRD: backend, UI, database, tes, dan sudah diuji di perangkat.
- `[~]` sebagian: kode ada, tetapi belum lengkap, belum diuji CI, atau belum diuji di perangkat.
- `[ ]` belum ada.

Catatan: sampai saat ini belum ada fase yang memenuhi seluruh Definition of Done. Karena itu semua fase masih `[~]` atau `[ ]`.

## Fase 1: Existing Core Audit & Stabilization [~]
- [x] Audit repo dan dokumen `docs/UPGRADE-IMPACT.md`
- [x] Hapus folder `src/` di root yang tidak dipakai build
- [x] `.gitignore` mengabaikan keystore dan file base64
- [x] Versi Android dan Cargo disamakan di 0.11.1
- [x] Rate limit per IP untuk login, setup, dan redeem pairing
- [x] Signing APK rilis dan CI hijau (dikonfirmasi pemilik)
- [ ] Verifikasi semua fitur lama di perangkat

## Fase 2: Dashboard & Adaptive Core [~]
- [x] Pembacaan baterai dan suhu (sysfs, dan dari Android lewat JNI)
- [x] Riwayat metrik di engine dan `GET /api/dashboard/metrics`
- [x] Health per layanan `GET /api/dashboard/health`
- [x] Mode adaptif (normal, saving, critical) di engine
- [x] Kartu dan grafik CPU di dashboard web
- [~] Dashboard Android: RAM dan riwayat masih dari sampel aplikasi
- [ ] CPU persen dan uptime di Android
- [ ] Koneksi aktif di dashboard Android (belum ada sumber data)
- [ ] Uji di banyak perangkat

## Fase 3: Advanced NAS & Storage [~]
- [x] Pencarian nama file (`GET /api/storage/search`)
- [x] Analitik ukuran per folder (`GET /api/storage/analytics`)
- [x] Pindah file dan folder (`POST /api/storage/move`)
- [x] Link sharing tersimpan di SQLite, token hanya disimpan dalam bentuk hash, dan link hanya baca
- [~] Layar Android untuk pindah, analitik, dan pencarian (kode ada, belum diuji di perangkat)
- [~] Upload dari penyimpanan lain lewat pemilih berkas
- [ ] Folder SAF yang permanen
- [ ] Preview dan filter jenis file
- [ ] Izin per file
- [ ] Sharing di layar Android

## Fase 4: Photo Backup & Recovery [~]
- [x] Unggah foto dengan cek tipe gambar
- [x] Deteksi duplikat berdasarkan SHA-256
- [x] Versi lama saat nama sama tapi isi berbeda (maksimal 3 versi)
- [x] Daftar, unduhan, dan pemulihan versi (`/api/photo/*`)
- [x] Backup terenkripsi (ekspor dan impor dengan password) di Settings
- [~] Layar foto dan album di Android (kode ada, belum diuji di perangkat)
- [ ] Dedup dua tahap (ukuran dan waktu dulu, hash bila cocok)
- [ ] Backup foto otomatis (WorkManager) dan MediaStore
- [ ] Backup terjadwal dan riwayat backup

## Fase 5: Network & Device Hub [~]
- [x] Daftar NEX lain (`/api/hub/nodes`), token tidak disimpan di server
- [x] Pairing dengan kode 6 digit berlaku 2 menit, lalu token baca saja
- [x] Riwayat request per jam, 7 hari (`/api/network/history`)
- [x] Akses Tailscale (`TailscaleAddress.kt`)
- [~] Network Center di Android: IP Wi-Fi, traffic hari ini, akses LAN, port server
- [ ] Layar Device Hub dan klien hub di Android
- [ ] Penemuan NEX di LAN (`_nex._tcp`). Saat ini `LanDiscovery.kt` hanya mengumumkan `_http._tcp`
- [ ] Hostname di LAN
- [ ] Manajemen jarak jauh antar perangkat
- [ ] Traffic jaringan dari backend (saat ini dari TrafficStats)

## Fase 6: Media Server [~]
- [x] Pemindaian folder `media/`, judul dan tahun dari nama file
- [x] Poster dan subtitle dari file pendamping (SRT diubah ke WebVTT)
- [x] Streaming dengan HTTP Range, tiket khusus sesi login
- [~] Kode direvisi, belum lolos CI
- [~] Tab Media di web dan layar Media di Android (layar Android belum diverifikasi)
- [ ] Durasi dan thumbnail
- [ ] Pengambilan metadata dari internet
- [ ] Transcoding
- [ ] Pemutar di Android (pemutaran saat ini hanya lewat browser)
- [ ] DLNA dan Chromecast (di luar lingkup PRD saat ini)

## Fase 7: App Center & Service Runtime [x]
- [x] Rencana disetujui: "install" berarti modul bawaan APK, runtime pihak ketiga ditunda
- [x] Backend `GET /api/apps`: status dari pemeriksaan nyata (`running`, `stopped`, `down`, `uninstalled`)
- [x] Backend install, uninstall, start, stop, restart, update (`/api/apps/*`), dengan tes di `tests/apps.rs`
- [x] Uninstall tidak menghapus data pengguna (file di penyimpanan tetap ada)
- [x] Aplikasi inti (Web Server, Database) tidak bisa dilepas atau dimatikan
- [x] Lolos CI dan diuji di perangkat (dikonfirmasi pemilik)
- [x] Layar App Manager di Android memakai `/api/apps` dengan tombol Pasang, Restart, Lepas (diuji di perangkat)
- Batasan (dicatat, bukan bagian DoD): dashboard web untuk aplikasi belum ada
- Batasan: configure per modul belum ada parameter yang bisa diatur
- Batasan: update hanya lewat rilis APK, tidak ada versi lain untuk diunduh
- Batasan: runtime pihak ketiga (Node, Python, PHP) ditunda di luar Fase 7

## Fase 8: Home Automation [~]
- [x] Rencana disetujui (keputusan: password backup di database, webhook masuk Fase 8)
- [x] Penjadwal (`src/scheduler.rs`): tick 30 detik, interval minimal 5 menit, mode kritis hanya menjalankan backup
- [x] Backup terjadwal dan manual ke folder `backups/` di folder data (bukan di penyimpanan), dengan password backup dari database
- [x] Aksi restart aplikasi bawaan (sama dengan Fase 7)
- [x] Webhook `POST /api/automations/webhook/{id}` dengan rahasia (disimpan sebagai hash), rate limit per IP
- [x] Riwayat jalan, dibatasi 100 entri terbaru
- [x] Tes di `tests/automation.rs` dan unit test di `automation.rs`
- [ ] Layar Automasi di Android (belum dibuat)
- [ ] Bagian Automasi di dashboard web (belum dibuat)
- [ ] Lolos CI dan diuji di perangkat
- Batasan: retensi backup belum ada. Backup yang sudah dibuat tidak dihapus otomatis, sesuai aturan PRD untuk data pengguna. Rencana awal lima backup terbaru dibatalkan.
- Batasan: penjadwal hanya berjalan saat server Running. Saat Android mematikan proses, jadwal tertunda.

## Fase 9: Security Center [~]
- [x] Password admin disimpan sebagai hash argon2
- [x] Lockout login: 5 kali salah dari satu IP, kunci 60 detik
- [x] Sesi 12 jam, bisa dicabut, dan daftar sesi (lihat dan cabut)
- [x] Setup admin hanya dari perangkat server
- [x] Rate limit per IP (HTTP 429)
- [x] API token baca saja, bisa dicabut, maksimal 365 hari
- [x] Daftar klien dan IP yang aktif
- [ ] Security Center di Android (layarnya belum dibuat)
- [ ] Audit log
- [ ] HTTPS
- [ ] Otorisasi perangkat
- [ ] Izin per fitur

## Fase 10: Advanced Hosting [~]
- [x] Hosting situs statis di `/sites/`
- [x] Aktifkan, nonaktifkan, dan hapus situs
- [x] Hostname per situs (backend dan UI)
- [x] Log akses situs
- [x] Port server
- [~] Banyak domain (backend selesai, UI Android belum)
- [~] Reverse proxy (backend selesai, UI Android belum; hanya tujuan 127.0.0.1)
- [~] Deploy dari Git (manual, ZIP GitHub publik; backend selesai, UI Android belum)

## Fase 11: Local AI Intelligence [ ]
- [ ] Analisis kesehatan server
- [ ] Analisis log dan error
- [ ] Rekomendasi

## Fase 12: Production Release [~]
- [x] Build debug dan release di GitHub Actions
- [x] APK rilis dengan signing dari secret repo
- [ ] Tes regresi, keamanan, dan performa
- [ ] Dokumentasi dan panduan instalasi
- [ ] Panduan backup dan pemulihan

## Di luar daftar fase PRD (tetap dipertahankan, jangan dihapus)

Ini fitur yang sudah ada sebelum PRD. Tidak ada fase PRD yang khusus untuk ini, jadi statusnya dicatat apa adanya.

- [x] Dokumentasi API (`/api/docs`) dan log 200 request terakhir (`/api/requests`)
- [x] Database key-value (`/api/db`)
- [x] WebSocket dan echo (`/api/ws`, `/api/ws/echo`)
- [~] Endpoint kustom (`/api/custom/:name`): route ada, belum diuji dan belum ada layar Android
- [~] Developer Tools di Android: tab untuk menguji endpoint
- [ ] Dashboard Android: menu hamburger

## Pemetaan penomoran lama ke PRD

Penomoran lama dipakai di dokumen sebelum PRD ini diterapkan. Ini pemetaannya:

| Penomoran lama | Dipetakan ke fase PRD |
|---|---|
| Fondasi, server, dashboard web, log | Fase 1 dan Fase 2 |
| Private cloud (file manager) | Fase 3 |
| Web hosting | Fase 10 |
| Developer platform | Di luar daftar PRD (lihat bagian di atas) |
| Jaringan dan keamanan (sesi, IP, Tailscale) | Fase 5 (jaringan) dan Fase 9 (keamanan) |
| Optimasi adaptif (suhu, baterai, RAM) | Fase 2 |
| Rilis (APK, tes, dokumentasi) | Fase 12 |
