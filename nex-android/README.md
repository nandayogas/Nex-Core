# NEX VPS - Android

Aplikasi Android untuk NEX VPS. Aplikasi memuat engine Rust (`libnex_core.so`) lewat JNI, lalu menjalankan server HTTP di Foreground Service dengan notifikasi persisten.

## Membuka project

1. Pasang Android Studio versi terbaru.
2. Pilih "Open", lalu pilih folder `nex-android`.
3. Tunggu Gradle sync selesai.

## Library Rust

Build `libnex_core.so` dijelaskan di `app/src/main/jniLibs/arm64-v8a/README.txt`. Di GitHub Actions, langkah ini sudah otomatis.

Kalau `libnex_core.so` tidak ada, aplikasi tetap terbuka tetapi status engine tampil "LIBRARY TIDAK DIMUAT".

## Layar

- Home: status server, Start/Stop/Restart, RAM, storage, CPU core, dan kecepatan jaringan.
- Cloud: pemakaian storage perangkat dan pintu masuk File Manager.
- Tools: Web Hosting, App Manager, Developer Tools.
- Network: IP Wi-Fi, traffic hari ini, akses LAN, dan port server.
- Settings: info perangkat, diagnosis izin, dan log server.

Layar File Manager dibuka dari tab Cloud. Login dengan password admin dulu, lalu bisa upload, unduh, buat folder, ganti nama, hapus, dan salin file.

## Izin dan perilaku sistem

- Aplikasi meminta izin notifikasi (Android 13 ke atas) dan pengecualian optimasi baterai. Tanpa keduanya, server bisa dihentikan sistem saat layar mati.
- Akses LAN hanya membind server ke IP Wi-Fi, bukan semua antarmuka, supaya jaringan seluler tidak ikut terbuka.
- Traffic hari ini dihitung dari TrafficStats. Angkanya seluruh perangkat, dihitung sejak aplikasi pertama kali membaca data hari itu.
- Unduhan dari File Manager disimpan di folder aplikasi (`Android/data/com.nex.vps/files/Download`). Tidak memakai folder Downloads publik, supaya tidak perlu izin penyimpanan tambahan.

## Catatan

- Aplikasi memakai HTTP cleartext (`usesCleartextTraffic`), karena server berjalan tanpa TLS. Jangan pakai di jaringan yang tidak tepercaya.
- Build dan tes dilakukan GitHub Actions. Android Studio bisa dipakai untuk melihat error lebih detail.
