# nex-core

Engine Rust untuk NEX VPS. Mengelola server HTTP, autentikasi, penyimpanan file, situs statis, layanan, dan log. Dipakai dari Android lewat JNI, atau dijalankan langsung di desktop atau Termux.

Status fase dan daftar fitur ada di `README.md` root.

## Endpoint HTTP

Endpoint publik:

- `GET /api/health`: status hidup dan versi.
- `GET /api/auth/state`: apakah password admin sudah dibuat.
- `POST /api/auth/setup`: buat password admin pertama, minimal 8 karakter, `{"password":"..."}`.
- `POST /api/auth/login`: login, mengembalikan `{"token":"...","expires_in":43200}`.
- `POST /api/auth/logout`: cabut sesi dengan header `Authorization: Bearer <token>`.
- `GET /sites/*`: situs statis yang di-host (sandbox).

Endpoint yang butuh token:

- `GET /api/status`: state engine (STOPPED, STARTING, RUNNING, STOPPING, ERROR), alamat bind, dan error terakhir.
- `GET /api/logs`: log server dari buffer memori (200 entri terbaru).
- `GET /api/storage`: pemakaian penyimpanan.
- `GET /api/files?path=`: isi satu folder.
- `GET /api/files/download?path=`: unduh satu file sebagai aliran.
- `POST /api/files/upload?path=`: upload satu file dengan body mentah, maksimal 512 MB. Tidak menimpa file yang sudah ada (409). Folder induk harus sudah ada.
- `POST /api/files/mkdir?path=`: buat satu folder baru.
- `POST /api/files/delete?path=`, `POST /api/files/rename?from=&to=`, `POST /api/files/copy?from=&to=`.
- `GET /api/sites`, `POST /api/sites`, `GET /api/sites/logs`, `POST /api/sites/toggle`, `POST /api/sites/delete`.
- `GET /api/services`, `POST /api/services/toggle`.
- `GET /api/db`, `GET /api/db/items?collection=`, `POST /api/db/set`, `POST /api/db/delete`: database key-value (maksimal 10.000 baris, 64 KB per nilai).
- `GET /api/ws/echo?token=`: WebSocket echo, butuh token sesi.
- `GET /api/clients`: IP yang aktif 5 menit terakhir.
- `GET /api/sessions`, `POST /api/sessions/revoke` (`{"id":"..."}`), `POST /api/sessions/revoke-others`: kelola sesi login.
- `GET /api/requests`: 200 request terakhir (tanpa query string).
- `GET /api/docs`: dokumentasi API dalam JSON.
- `GET /api/tokens`, `POST /api/tokens` (`{"name":"laptop","days":30}`), `POST /api/tokens/revoke` (`{"id":1}`): kelola API token. Butuh login admin.

API token (`nex_...`) hanya bisa dipakai untuk endpoint GET yang butuh token.
- `GET /api/ws` (upgrade WebSocket): setiap 2 detik server mengirim `{"type":"snapshot","status":{...},"logs":[...]}`. Token dikirim lewat query `?token=...`. Saat server berhenti, koneksi ditutup.

`/api/status`, `/api/logs`, dan `/api/ws` butuh token. Sesi berlaku 12 jam. Lima kali password salah berturut-turut dari satu IP mengunci login dari IP itu selama 60 detik. IP lain tidak ikut terkunci.

## Database log (SQLite)

Log disimpan di SQLite. Lokasi file diatur lewat env `NEX_DB` (default `nex.db`). Riwayat tetap ada setelah server dimulai ulang, dibatasi 10.000 baris terbaru. Memakai rusqlite (bundled), bukan SQLx, supaya lebih ringan untuk build di HP.

## Dashboard web

`GET /` menampilkan dashboard: login, status, dan log. Start dan Stop dilakukan dari aplikasi Android, bukan dari dashboard, karena dashboard berjalan di server HTTP itu sendiri.

## Menjalankan di desktop atau Termux

    cargo run

Default bind `127.0.0.1:8080`. Untuk akses dari LAN:

    NEX_BIND=0.0.0.0:8080 cargo run

## Tes

    CARGO_BUILD_JOBS=1 cargo test

## JNI untuk Android

Fungsi JNI berada di `com.nex.vps.NativeBridge`:

    external fun nativeInit(dbPath: String): Boolean
    external fun nativeStart(bind: String): Boolean
    external fun nativeStop(): Boolean
    external fun nativeStatus(): String   // JSON
    external fun nativeLogs(): String     // JSON array

Library dimuat dengan `System.loadLibrary("nex_core")`.

Build untuk Android (butuh Android NDK):

    rustup target add aarch64-linux-android
    cargo install cargo-ndk
    cargo ndk -t arm64-v8a -o ../nex-android/app/src/main/jniLibs build --release

Build ini dan tes dijalankan GitHub Actions setiap push ke `main`.

## Akses LAN

Default server hanya di loopback (`127.0.0.1`). Akses dari perangkat lain di Wi-Fi yang sama diaktifkan lewat switch "Akses dari LAN" di aplikasi. Server hanya di-bind ke IP Wi-Fi, bukan semua antarmuka, supaya jaringan seluler tidak ikut terbuka. Login admin tetap wajib.
