# nex-core v0.5.0

Rust core engine untuk NEX VPS (Phase 1-5), dengan lapisan JNI untuk Android.

## Endpoint HTTP

- `GET /api/health` : status hidup dan versi
- `GET /api/status` : state engine (STOPPED, STARTING, RUNNING, STOPPING, ERROR), alamat bind, dan error terakhir
- `GET /api/logs` : log server dari buffer memori (200 entri terbaru)
- `GET /api/files?path=` : isi satu folder (butuh token)
- `GET /api/storage` : pemakaian penyimpanan (butuh token)
- `GET /api/files/download?path=` : unduh satu file sebagai aliran (butuh token)
- `POST /api/files/upload?path=` : upload satu file dengan body mentah, maksimal 512 MB. Tidak menimpa file yang sudah ada (409). Folder induk harus sudah ada (butuh token)
- `POST /api/files/mkdir?path=` : buat satu folder baru, folder induk harus sudah ada (butuh token)

## Database log (SQLite)

Log disimpan ke SQLite di file yang ditentukan env `NEX_DB` (default `nex.db`).
Riwayat tetap ada setelah server dimulai ulang, dan dibatasi 10.000 baris terbaru.
Memakai rusqlite (bundled), bukan SQLx, karena lebih ringan untuk build di HP.

## Menjalankan di desktop / Termux

    cargo run

Default bind `127.0.0.1:8080`. Untuk akses dari LAN:

    NEX_BIND=0.0.0.0:8080 cargo run

## Tes

    CARGO_BUILD_JOBS=1 cargo test

## JNI untuk Android

Fungsi JNI berada di `com.nex.vps.NativeBridge`:

    external fun nativeStart(bind: String): Boolean
    external fun nativeStop(): Boolean
    external fun nativeStatus(): String   // JSON
    external fun nativeLogs(): String     // JSON array

Library dimuat dengan `System.loadLibrary("nex_core")`.

Build untuk Android (butuh Android NDK):

    rustup target add aarch64-linux-android
    cargo install cargo-ndk
    cargo ndk -t arm64-v8a -o ../app/src/main/jniLibs build --release

Catatan: kode ini belum pernah dikompilasi di sisi saya. Build Android belum diuji.

## Manajemen layanan (Phase 4, App Manager)

Lima layanan: Web Server, Database, API Server, File Server, dan Website Hosting.
Web Server dan Database selalu aktif. API Server, File Server, dan Website Hosting bisa dimatikan.
Status aktif disimpan di SQLite (tabel `services`) dan tetap sama setelah restart.

- `GET  /api/services`        : daftar layanan dengan `enabled`, `running`, `toggleable`, dan `detail` (butuh token)
- `POST /api/services/toggle` : body `{"id":"file_server","enabled":false}` (butuh token). Web Server dan Database menjawab 400.

Saat layanan dimatikan, permintaan ke rutenya ditolak dengan 503:
- API Server mati: semua `/api/*` ditolak, kecuali `/api/health`, `/api/auth/*`, dan `/api/services*`
  (supaya layanan tetap bisa dinyalakan lagi).
- File Server mati: `/api/files*` dan `/api/storage` ditolak.
- Website Hosting mati: `/sites/*` ditolak. Pengelolaan situs di `/api/sites` tetap bisa dipakai.

Dari Android: tombol "App Manager" di layar utama.

## WebSocket

- `GET /api/ws` (upgrade WebSocket): setiap 2 detik server mengirim JSON
  `{"type":"snapshot","status":{...},"logs":[...]}`. Saat server berhenti, koneksi ditutup.

## Autentikasi admin

- `GET  /api/auth/state`  : apakah password admin sudah dibuat (publik)
- `POST /api/auth/setup`  : buat password admin pertama, minimal 8 karakter `{"password":"..."}`
- `POST /api/auth/login`  : login, mengembalikan `{"token":"...","expires_in":43200}`
- `POST /api/auth/logout` : cabut sesi dengan header `Authorization: Bearer <token>`

`/api/status`, `/api/logs`, dan `/api/ws` butuh token. Untuk WebSocket, token dikirim
lewat query `?token=...`. Sesi berlaku 12 jam. Lima kali password salah berturut-turut
dari satu IP mengunci login dari IP itu selama 60 detik. IP lain tidak ikut terkunci.

## Dashboard web

- `GET /` : halaman dashboard (login, status, log). Tanpa data server di halaman ini.
- Start dan Stop server dilakukan dari aplikasi Android, bukan dari dashboard, karena dashboard berjalan di server HTTP itu sendiri.

Dashboard hanya bisa diakses dari HP itu sendiri (`http://localhost:8080`) sampai akses LAN dibuka di Phase 3 berikutnya.

## Akses LAN

Default server hanya di loopback (`127.0.0.1`). Akses dari perangkat lain di Wi-Fi yang sama
diaktifkan lewat switch "Akses dari LAN" di aplikasi. Server hanya di-bind ke IP Wi-Fi,
bukan semua antarmuka, supaya jaringan seluler tidak ikut terbuka. Login admin tetap wajib.

Koneksi LAN masih HTTP biasa, belum terenkripsi. Gunakan hanya di Wi-Fi rumah.
