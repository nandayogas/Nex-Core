# NEX VPS - Android (tahap awal)

Project Android ini memuat engine Rust (`libnex_core.so`) lewat JNI dan menampilkan
tombol Start, Stop, status, dan log.

## Membuka project

1. Pasang Android Studio di laptop atau PC (versi terbaru).
2. Buka Android Studio, pilih "Open", lalu pilih folder `nex-android`.
3. Tunggu Gradle sync selesai. Android Studio akan membuat Gradle wrapper otomatis.

## Menyiapkan library Rust

Ikuti langkah di `app/src/main/jniLibs/arm64-v8a/README.txt`.
Tanpa `libnex_core.so`, aplikasi tetap bisa dibuka, tetapi akan menampilkan
"LIBRARY TIDAK DIMUAT".

## Menjalankan

Hubungkan HP Android dengan USB debugging aktif, lalu tekan Run di Android Studio.
Atau build APK lewat menu Build > Build APK.

## Catatan

- Lokasi database log belum bisa diatur dari Android. Saat ini engine memakai
  `nex.db` di folder kerja proses, yang kemungkinan tidak bisa ditulis di aplikasi Android.
  Ini akan diperbaiki dengan fungsi `nativeInit(dbPath)` di versi Rust berikutnya.
- Server berjalan di Foreground Service (`ServerService`) dengan notifikasi persisten,
  sehingga tetap hidup saat aplikasi ditutup. Service tidak dijalankan ulang otomatis
  jika proses dihentikan sistem (`START_NOT_STICKY`); pemulihan otomatis belum ada.
- Project ini belum pernah dibuild. Kalau Android Studio menampilkan error, kirim pesannya.
