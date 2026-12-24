# Upgrade Impact Report: NEX HOME SERVER

Dokumen ini dibuat dari audit read-only repo. Status diperbarui setiap fase selesai.

> **Catatan penomoran:** nomor fase di dokumen ini mengikuti PRD (`docs/PRD.md`). Beberapa judul bagian lama memakai penomoran sebelum PRD, dan pemetaannya ada di `CHECKLIST.md`. Ini upgrade dari NEX CORE yang sudah ada, bukan aplikasi baru.

## Kondisi awal (audit)

- Rust core: 11 modul di `nex-core/src`, sekitar 4.600 baris, 23 file tes.
- API: sekitar 50 route dengan pola datar (`/api/files/*`, `/api/sites/*`). PRD meminta grup `/api/<modul>/*`. Route lama dipertahankan.
- Android: sekitar 25 file Compose dan `ServerService`.
- Tabel SQLite: `kv`, `admin`, `sessions`, `api_tokens`, `devices`, `auth_settings`, `sites`, `site_access`, `site_host`, `services`, `logs`.

## Status per modul

| Modul | Status | Catatan |
|---|---|---|
| 01 Dashboard | Sebagian besar ada | Traffic jaringan masih di SharedPreferences, belum di backend. |
| 02 Storage | Sebagian besar ada | Belum ada search, move, analytics, izin per file, dan akses SAF. |
| 03 Photo | Belum ada | |
| 04 Media | Belum ada | Transcoding bergantung perangkat. |
| 05 Network | Sebagian | Belum ada riwayat koneksi dan monitoring traffic di backend. |
| 06 Device Hub | Belum sesuai PRD | Tabel `devices` saat ini untuk klien, bukan registry beberapa instalasi. |
| 07 App Center | Belum sesuai PRD | `services` hanya flag database. Perlu lifecycle runtime nyata. |
| 08 Automation | Belum ada | |
| 09 Security | Sebagian besar ada | Belum ada audit event dan rate limiting. |
| 10 Recovery | Sebagian | Backup terenkripsi sudah ada. Belum ada backup terjadwal dan riwayat. |
| 11 Hosting | Sebagian | Belum ada reverse proxy, deploy Git, dan runtime dinamis. |
| 12 Intelligence | Belum ada | |

## Konflik yang perlu diputuskan

1. Nama tabel `devices`: PRD dan kode saat ini memakai nama yang sama untuk hal berbeda. Usulan: `hub_devices` untuk Device Hub.
2. Service sebagai flag database: melanggar PRD. Harus diganti lifecycle runtime.
3. Runtime Node, Python, PHP di Android tanpa root: ditunda.
4. Alpine ARM64 dan Local AI: fase akhir.

## Log perubahan

### Fase 1, Stabilisasi (berjalan)

- Menghapus folder `src/` di root yang tidak dipakai build.
- `.gitignore` mengabaikan `*.jks`, `*.b64`, dan `keystore.properties`.
- Menambah dokumen ini dan memperbarui `README.md`.
- Sinkronisasi versi: Android `versionName` 0.11.1 (sama dengan `Cargo.toml`), `versionCode` 8.
- Rate limit per IP (`src/ratelimit.rs`, 60 permintaan per menit) untuk `/api/auth/login`, `/api/auth/setup`, dan `/api/hub/pair/redeem`. Balasan HTTP 429. Tes di `tests/rate_limit.rs` dan unit test di `ratelimit.rs`.
- Belum dikerjakan: verifikasi fitur lama di perangkat.

### Fase 2, Dashboard dan Adaptive Core (diterapkan, menunggu CI)

- `monitor.rs`: pembacaan baterai (`/sys/class/power_supply`) dan suhu tertinggi (`/sys/class/thermal`), dengan tes parsing.
- `engine/mod.rs`: `StatusView` punya field `power`. Riwayat metrik 60 titik di memori, dibatasi satu titik tiap 2 detik.
- `http/mod.rs`: route baru `GET /api/dashboard/metrics`. Route lama tidak berubah.
- `web/index.html`: kartu CPU, RAM, tekanan, suhu dan baterai, serta grafik riwayat CPU.
- `tests/dashboard.rs`: tes auth dan riwayat.
- Android (ditambahkan kemudian): `NativeBridge.nativeSetDevicePower` mengirim level baterai, status pengisian, dan suhu dari broadcast baterai ke `monitor::set_android_power`. Nilai ini dipakai hanya untuk kolom yang tidak bisa dibaca dari sysfs (`monitor::merge_power`). Karena sysfs mungkin tidak terbaca dari sandbox aplikasi, suhu dari Android adalah suhu baterai, bukan suhu tertinggi zona termal. Sumber suhu tidak ditandai di respons API.
- `DashboardScreen.kt`: CPU, RAM, baterai, dan suhu diambil dari `/api/status` (kolom `resources` dan `power`). Tile Baterai dan Suhu baru ditambahkan. Riwayat RAM di grafik masih dari sampel aplikasi. Mode hemat tetap memakai `PowerPolicy` karena keputusannya berasal dari sisi Android.
- Health service: `GET /api/dashboard/health` mengembalikan `ok`, `down`, atau `stopped` per layanan (`src/http/mod.rs`, tes di `tests/dashboard.rs`). Listener diperiksa dengan TCP connect 500 ms, database dengan membaca koleksi KV. Status tidak mengubah state service.
- Mode adaptif (`monitor::decide_mode`): `normal`, `saving`, atau `critical`, dari tekanan RAM/CPU, suhu, dan baterai (hanya saat tidak dicas). Ambang: suhu 42 C (hemat) dan 45 C (kritis), baterai 20% (hemat) dan 5% (kritis). Mode ada di `/api/status` dan di dashboard Android.
- Efek di server: riwayat metrik dijarangkan 4 kali (hemat) dan 15 kali (kritis). Health layanan (`/api/dashboard/health`) memakai hasil cache 10 detik (hemat) atau 60 detik (kritis), dan respons memuat `mode` serta `cached`.
- Belum dikerjakan: riwayat RAM di grafik dari backend, dan verifikasi di perangkat.

### Fase 3, Advanced NAS dan Storage (backend diterapkan, Android belum)

- `storage/mod.rs`: `search` (rekursif, tanpa huruf besar kecil, dibatasi hasil dan jumlah entri), `analytics` (ukuran per isi folder, rekursif), dan `usage_bytes` memakai fungsi hitung yang sama.
- `shares.rs`: link disimpan di SQLite (tabel `storage_shares`, migrasi aditif). Token disimpan sebagai hash SHA-256. Hanya mode baca.
- `http/mod.rs`: route baru `GET /api/storage/search`, `GET /api/storage/analytics`, `POST /api/storage/move`. Pindah memakai `rename` yang sudah ada.
- `tests/phase3.rs`: tes search, analitik, pindah, dan link yang bertahan setelah database dibuka ulang.
- `tests/storage_http.rs`: tes HTTP ketiga route baru (port 18190): wajib login, path di luar root ditolak, urut analitik, pindah tanpa menimpa (409).
- Analitik dibatasi 500 entri teratas (`ANALYTICS_MAX_ENTRIES`). Total tetap mencakup semua entri, dan respons memuat `truncated`.
- Penghitungan ukuran folder besar masih tanpa batas waktu. Perlu diuji di HP dengan banyak file.
- Android (kode ditulis, belum dikompilasi dan belum diuji di perangkat): `StorageTools.kt` berisi `StorageApi` (search, analytics, move), `AnalyticsDialog`, dan `SearchHitRow`. `FileManagerScreen.kt`: chip "Semua subfolder" memakai pencarian server (debounce 350 ms), tombol Analitik di bilah bawah, dan pindah memakai `/api/storage/move`.
- Storage eksternal: upload dari kartu SD atau flashdisk lewat pemilih berkas sistem (Storage Access Framework, `OpenDocument`) sudah berjalan. Belum ada folder SAF yang dipasang permanen, dan akses LAN ke storage eksternal ditunda.
- Belum dikerjakan: tombol pindah dan panel analitik di Android, pencarian di Android memakai endpoint baru, dan storage eksternal lewat SAF.

### Fase 4, Photo Backup dan Recovery (backend diterapkan, Android belum)

- `photos.rs`: metadata foto di SQLite (tabel `photo_items` dan `photo_versions`, migrasi aditif). Validasi nama dan album, deteksi tipe lewat byte pertama (JPEG, PNG, GIF, WEBP, HEIC), dan batas 3 versi per foto.
- `http/mod.rs`: route `POST /api/photo/upload`, `GET /api/photo/list`, `GET /api/photo/file`, `GET /api/photo/versions`, `POST /api/photo/restore`. Upload di-stream sambil dihitung SHA-256-nya.
- Duplikat: isi sama dengan foto lain dijawab `duplicate` dan tidak disimpan. Nama sama dengan isi berbeda menjadi `versioned`.
- `tests/photos.rs`: tes store, batas versi, upload, duplikat, penolakan non-gambar, dan wajib login.
- Perbaikan: foto yang filenya sudah dihapus bisa diunggah lagi (sebelumnya dijawab `duplicate` atau `unchanged`).
- `web/index.html`: unggah foto dari perangkat lain (banyak file, satu per satu).
- Android (kode ditulis, belum dikompilasi dan belum diuji di perangkat): `PhotoScreen.kt` (grid, album, lihat, pulihkan versi, impor manual lewat pemilih foto sistem) dan `PhotoApi.kt`. Menu "Foto" di drawer.
- Tidak dikerjakan: WorkManager (backup terjadwal) dan `MediaStoreReader.kt`.

### Fase 5, Network dan Device Hub (backend diterapkan, Android belum)

- `hub.rs`: registry NEX lain di tabel `hub_nodes` (nama dan alamat saja, tanpa token). Validasi alamat http atau https, batas 20 node.
- `pairing.rs`: satu kode pairing 6 digit, berlaku 2 menit, dibatalkan setelah 5 kali salah, disimpan sebagai hash di memori.
- `connections.rs`: riwayat request per jam dan per IP di tabel `connection_history`, dibatasi 7 hari. Dicatat dari middleware request.
- `http/mod.rs`: `/api/hub/nodes` (daftar, tambah, hapus), `/api/hub/pair` (buat kode, hanya sesi), `/api/hub/pair/redeem` (tanpa login, dijaga kode), `/api/network/history`.
- Token hasil pairing adalah token baca saja. Token ini tidak bisa mengubah daftar node, karena pengubahan hanya lewat sesi.
- `tests/hub.rs`: alur pairing dari awal sampai akhir, dan token pairing tidak bisa menambah node.
- Belum dikerjakan: HubScreen, HubClient (panggilan ke NEX lain dari Android), NsdManager untuk penemuan di LAN, dan layar kode pairing.

### Fase 6 sampai 12

Belum dimulai. Menunggu persetujuan per fase.

### Perbaikan backup (kode ditulis, belum dikompilasi)

- Engine lama dibuang sebelum restore, sehingga Start berikutnya membuka database hasil restore.
- Data lama dipindah ke `pre-restore-<waktu>` (satu salinan terbaru), dan dikembalikan jika pemasangan gagal.
- Dialog konfirmasi sebelum restore. `allowBackup="false"`.

### Fase 8, Home Automation (backend selesai, belum lolos CI)

- Tabel baru `automations`, `automation_runs`, dan `automation_settings` (aditif).
- `automation.rs`: validasi, penyimpanan, `is_due`. Rahasia webhook disimpan sebagai hash SHA-256. Password backup disimpan di database sesuai keputusan pemilik dan tidak pernah dikirim ke klien.
- `scheduler.rs`: penjadwal Tokio, tick 30 detik. Berjalan saat server Running. Mode kritis hanya menjalankan backup.
- Aksi: `backup` (memakai `backup::export` ke `<data>/backups/`) dan `restart_app` (memakai aturan Fase 7).
- Route: `/api/automations` (daftar dan buat), `toggle`, `delete`, `run`, `runs`, `backup-password`, dan `webhook/{id}`.
- Deviasi dari rencana: tidak ada retensi lima backup terbaru. Backup tidak dihapus otomatis, karena PRD melarang penghapusan data pengguna.
- Engine: `automations()` dan `data_dir()` (induk dari folder penyimpanan, tersedia lewat `with_db`).
- Belum ada: layar Android dan bagian web. Belum dikompilasi di sandbox.

### Fase 7, App Center (backend selesai, belum lolos CI)

- Tabel baru `service_installs` (aditif). Default aplikasi terpasang, jadi data lama tetap berlaku.
- `services.rs`: `is_installed` dan `set_installed`. `is_enabled` sekarang juga mengembalikan false untuk aplikasi yang dilepas.
- Route baru `GET /api/apps` (status dari pemeriksaan nyata), `POST /api/apps/install`, `uninstall`, `start`, `stop`, `restart`, `update`. Route `/api/services*` lama tidak diubah.
- `/api/apps` dibebaskan dari gerbang layanan API, supaya API Server yang dimatikan tetap bisa dinyalakan lagi.
- Uninstall tidak menghapus data di penyimpanan.
- Update: tidak ada versi lain untuk diunduh, jadi balasannya `updated: false`.
- Belum ada: configure per modul, layar Android, dashboard web untuk aplikasi.
- Tes: `tests/apps.rs`. Belum dikompilasi di sandbox, karena akses crates.io ditolak.

### Fase 6, Media Server (revisi, belum dikompilasi di sandbox)

- Tabel `media_items` (aditif, kolom `title`, `year`, `poster_path`, `subtitle_path` ditambahkan lewat `ALTER TABLE` jika belum ada). Baris lama tetap.
- Pemindaian hanya membaca folder `media/` di penyimpanan. Folder dibuat otomatis jika belum ada. File di luar folder ini tidak diindeks, dan catatan lama di luar folder itu dibuang saat pemindaian berikutnya. File asli tidak pernah diubah.
- Judul dan tahun dari nama file: `Judul Film (2019).mp4` menjadi judul "Judul Film" dan tahun 2019. Tanpa tahun, judul sama dengan nama file.
- Poster dan subtitle berupa file pendamping dengan nama sama: `.jpg`, `.jpeg`, `.png`, `.webp` untuk poster, serta `.srt` atau `.vtt` untuk subtitle. Tidak ada endpoint unggah.
- Route: `/api/media/list` (pencarian lewat path dan judul), `scan`, `ticket`, `stream` (HTTP Range), `poster`, `subtitle`. `poster` dan `subtitle` memakai tiket yang sama dengan `stream`. SRT diubah ke WebVTT saat disajikan.
- Tiket hanya dibuat dari sesi login. API token mendapat 403, karena tiket diperiksa lewat daftar sesi. Sebelum revisi ini, tiket dari API token dibuat tetapi tidak pernah bisa dipakai.
- Tiket tidak tercatat di log aplikasi, karena logger hanya mencatat path. Tiket tetap terlihat di riwayat browser dan berlaku 4 jam. Setelah logout, semua tiket ikut dicabut.
- Layanan "Media Server" bisa dimatikan. Tab Media di web dan layar Media di Android.
- Belum ada: durasi, thumbnail otomatis, pengambilan metadata dari internet, transcoding, pemutar Android (pemutaran hanya lewat browser), dan DLNA.
- Verifikasi: tes unit `parse_title`, `srt_to_vtt`, `poster_mime`, dan migrasi database lama. Tes integrasi `tests/media.rs`. Kompilasi dan tes belum dijalankan di sandbox, karena akses crates.io ditolak. Harus lolos di CI sebelum fase ini dianggap selesai.

### Fase 10, Advanced Hosting (backend, belum dikompilasi di sandbox)

- Tabel baru (aditif): `site_domain` (banyak hostname per situs), `site_meta` (penanda migrasi), dan `proxy_routes` (rute reverse proxy). Tabel `site_host` lama tidak diubah dan disalin sekali ke `site_domain`.
- Endpoint lama `/api/sites/host` tetap berjalan, tetapi menggantikan semua hostname situs. Endpoint baru ada di `/api/sites/domains*`.
- Reverse proxy hanya meneruskan ke `127.0.0.1` pada port 1024 ke atas, bukan port server NEX sendiri. Request dan respons di-buffer penuh. WebSocket dan streaming belum didukung.
- Deploy dari GitHub: `POST /api/sites/deploy`, manual, lewat ZIP `codeload.github.com`. Menambah dependensi `ureq` (HTTPS). Cargo.lock ikut berubah saat build pertama.
- File situs yang sudah ada tidak dihapus saat deploy. File dengan nama sama ditimpa.
- Fase 9 dilewati atas permintaan pemilik proyek.
- Layar Android untuk domain, proxy, dan deploy belum dibuat. Uji di CI dan perangkat belum dilakukan.
- Rincian keputusan ada di `docs/PHASE-10-PLAN.md`.