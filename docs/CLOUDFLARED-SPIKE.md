# Spike: cloudflared di Android ARM64

Tujuan: menjawab satu pertanyaan sebelum Phase 2 dimulai. Bisakah binary resmi cloudflared dijalankan dari aplikasi NEX di Android ARM64 tanpa root, dan tetap hidup saat aplikasi berpindah ke latar belakang?

Status: BELUM DIJALANKAN. Dokumen ini berisi fakta yang sudah diverifikasi, hipotesis, dan langkah uji. Hasilnya hanya bisa didapat dari perangkat.

## Fakta yang sudah diverifikasi (sumber resmi)

- Cloudflare menyediakan binary `cloudflared-linux-arm64` di halaman unduhan resmi (developers.cloudflare.com, dan release di github.com/cloudflare/cloudflared).
- Binary itu standalone, tanpa paket tambahan.

## Hal yang belum diverifikasi (harus diuji)

1. Apakah Android mengizinkan exec binary dari folder data aplikasi untuk targetSdk ini. Pembatasan eksekusi dari folder data berbeda-beda antar versi Android. Jalur yang biasa dipakai adalah folder library native aplikasi (`nativeLibraryDir`), dengan binary dikemas sebagai `libcloudflared.so` di `jniLibs`.
2. Apakah proses tetap hidup saat aplikasi di latar belakang dan saat perangkat masuk Doze. Layanan foreground NEX sudah ada, jadi kemungkinan besar bisa, tetapi belum diuji untuk proses anak.
3. Cara meneruskan token tunnel. Argumen baris perintah terlihat di daftar proses. Ini perlu dihindari, misalnya dengan variabel lingkungan atau berkas konfigurasi di folder privat.

## Yang TIDAK boleh dilakukan

- Memakai checksum dari mirror pihak ketiga. Ambil checksum dari release resmi cloudflare/cloudflared dan verifikasi sebelum binary dipakai.
- Menaruh token tunnel di kode, di repo, atau di log.
- Menganggap spike lulus hanya karena binary bisa dijalankan dengan `--version`. Itu bukan bukti tunnel berfungsi.

## Langkah uji (di perangkat)

1. Unduh `cloudflared-linux-arm64` dari release resmi. Catat SHA256 dari file checksum resmi, lalu bandingkan dengan hasil `sha256sum`.
2. Jalankan `cloudflared --version` lewat `ProcessBuilder` dari aplikasi uji, dengan binary di `nativeLibraryDir`. Catat apakah berhasil dan pesan errornya jika gagal.
3. Jalankan tunnel dengan token uji dari akun Cloudflare milik pemilik. Token diberikan lewat variabel lingkungan, bukan argumen.
4. Pastikan log menunjukkan koneksi tunnel terdaftar. Cari baris dari cloudflared yang menyatakan koneksi berhasil. Jangan menilai dari keluaran `--version` saja.
5. Buka hostname publik dari jaringan seluler (data), bukan Wi-Fi. Catat apakah halaman dari server NEX muncul.
6. Pindahkan aplikasi ke latar belakang selama 15 menit dan nyalakan layar sesekali. Catat apakah proses cloudflared masih hidup dan tunnel masih bisa diakses.
7. Matikan koneksi internet selama 60 detik, lalu nyalakan lagi. Catat apakah tunnel terhubung kembali tanpa intervensi.
8. Matikan proses cloudflared dari luar aplikasi. Catat apakah aplikasi mendeteksinya dan bisa menjalankannya lagi.

## Kriteria lulus

Spike LULUS jika langkah 1 sampai 5 berhasil, dan langkah 6 atau 7 berhasil dengan catatan yang jelas. Setelah lulus, Phase 2 bisa dibuat rencananya.

Spike GAGAL jika langkah 2 atau 3 tidak bisa dipenuhi di perangkat tanpa root. Dalam kasus itu, opsi berikutnya perlu dibahas dulu: port forwarding di router, atau jalur lain yang belum ada dalam PRD.

## Keputusan setelah spike

Hasil spike ditulis di dokumen ini, lalu dibawa ke persetujuan pemilik sebelum Phase 2 dikerjakan.
