# NEX VPS

- `nex-core/`: engine Rust (server, API, log SQLite, JNI)
- `nex-android/`: aplikasi Android (Compose) yang memanggil engine lewat JNI

Build otomatis dijalankan oleh GitHub Actions (`.github/workflows/build.yml`).
Hasil APK bisa diunduh dari halaman run Actions, di bagian Artifacts.
