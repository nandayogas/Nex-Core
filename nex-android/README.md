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

Tata letak mengikuti sketsa desain: app bar dengan menu, kartu status dengan ilustrasi server, grid metrik 2x2 dengan grafik, dan bilah navigasi bawah berikon.

- Home: status server, uptime, koneksi aktif, CPU core, RAM dengan riwayat, storage, kecepatan jaringan, dan tombol Start, Stop, Restart.
- Cloud: pemakaian storage perangkat, kartu Cloud Anda, dan daftar folder server setelah login admin.
- Tools: Web Hosting, App Manager, Developer Tools.
- Network: IP Wi-Fi, traffic hari ini, koneksi aktif, port server, akses LAN, dan akses Tailscale (VPN).
- Settings: profil perangkat, lalu baris menu untuk info perangkat, diagnosis, log server, dan tentang aplikasi.

Setiap layar lanjutan (File Manager, App Manager, Web Hosting, Developer Tools, Security Center) memakai layout yang sama. Logika dan API-nya tidak berubah.

Nilai yang belum punya sumber data ditampilkan "—", bukan angka contoh. Contohnya CPU persen, karena Android tidak menyediakan sumbernya tanpa root.

Layar File Manager dibuka dari tab Cloud. Login dengan password admin dulu, lalu bisa upload, unduh, buat folder, ganti nama, hapus, dan salin file.

## Izin dan perilaku sistem

- Aplikasi meminta izin notifikasi (Android 13 ke atas) dan pengecualian optimasi baterai. Tanpa keduanya, server bisa dihentikan sistem saat layar mati.
- Akses LAN hanya membind server ke IP Wi-Fi, bukan semua antarmuka, supaya jaringan seluler tidak ikut terbuka.
- Traffic hari ini dihitung dari TrafficStats. Angkanya seluruh perangkat, dihitung sejak aplikasi pertama kali membaca data hari itu.
- Unduhan dari File Manager disimpan di folder aplikasi (`Android/data/com.nex.vps/files/Download`). Tidak memakai folder Downloads publik, supaya tidak perlu izin penyimpanan tambahan.

## Catatan

- Aplikasi memakai HTTP cleartext (`usesCleartextTraffic`), karena server berjalan tanpa TLS. Jangan pakai di jaringan yang tidak tepercaya.
- Build dan tes dilakukan GitHub Actions. Android Studio bisa dipakai untuk melihat error lebih detail.
