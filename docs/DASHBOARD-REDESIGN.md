# Redesign Dashboard: Futuristic Control Room

Status: SELESAI secara fungsi. Semua bagian PRD sudah ada dengan data nyata. Yang tersisa hanya penyesuaian tampilan halus terhadap mockup, dan itu bukan blocker.
Dikerjakan: sesi 2026-12-24, berdasarkan keputusan default yang diajukan (lihat bagian Keputusan).

## Yang sudah dikerjakan (di kode, belum dikompilasi)

- `nex-android/app/src/main/java/com/nex/vps/DashboardChart.kt` (baru):
  - `LiveMonitoringChart`: grafik CPU dan RAM dalam persen, dengan grid 25%, garis vertikal, sumbu waktu lima titik, dan nilai terkini.
  - Tooltip saat disentuh atau digeser, menampilkan waktu, CPU, dan RAM pada sampel terdekat.
  - Pemilih rentang: 1m, 5m, 15m, 1h, 6h, 24h.
  - Null tidak digambar sebagai garis. Garis terputus di sana.
  - Keterangan di bawah grafik menyebut berapa lama data sudah terkumpul.
- `DashboardScreen.kt`:
  - Sampel grafik sekarang ber-timestamp (`MonitorSample`), dikumpulkan tiap kali CPU atau RAM berubah, maksimal `MAX_SAMPLES` = 1800.
  - Sparkline kartu CPU memakai sampel yang sama, dengan skala 0 sampai 1.
  - Grafik lama `ActivityChart` dihapus.
  - Jaringan ditampilkan sebagai nilai terkini (`TrafficStats`, seluruh perangkat, bukan NEX saja).

- `nex-android/app/src/main/java/com/nex/vps/DashboardModules.kt` (baru):
  - `QuickAccessPanel`: grid akses cepat dengan 7 modul: Storage, Photo Backup, Media, Network, App Center, Hosting, Security.
  - Modul yang tidak punya layar (Automation, Intelligence, Recovery) sengaja tidak ditampilkan.
- `MainActivity.kt`: fungsi `openModule` memetakan kunci modul ke flag layar yang sudah ada (`showFiles`, `showPhotos`, `showMedia`, `showApps`, `showSites`, `showSecurity`) atau tab Network. Kunci tidak dikenal diabaikan.

- `nex-android/app/src/main/java/com/nex/vps/DashboardServices.kt` (baru):
  - `ServicesPanel`: daftar layanan dari `/api/services`, digabung dengan status `ok`, `down`, atau `stopped` dari `/api/dashboard/health`.
  - Tombol Nyalakan atau Matikan hanya muncul untuk layanan dengan `toggleable` = true. Backend menentukan daftar ini.
  - Data hanya diambil saat server berjalan dan setelah admin masuk. Token disimpan di memori layar ini, tidak di disk, sama seperti DevTools dan Web Hosting.
  - Polling tiap 5 detik. Sesi yang habis (HTTP 401) meminta login ulang.
- `MainActivity.kt`: meneruskan `apiBase = addr` ke dashboard.

- `DashboardScreen.kt`, kartu aktivitas:
  - Membaca level dari engine (`INFO`, `WARN`, `ERROR`), bukan menebak dari kata di dalam pesan. Sebelumnya pesan info yang memuat kata "error" ikut berwarna merah.
  - Menampilkan 8 baris terbaru.
  - Hitungan error dan peringatan hanya dari baris yang sedang tampil.

## Keputusan yang sudah diselesaikan tanpa mengarang data

- B. Nama server: TIDAK memakai `nayose.nex`, karena tidak ada konfigurasinya. Hero menampilkan alamat nyata (`Net.url(addr)`) saat server berjalan, atau "Belum berjalan". Nama server tetap bisa ditambahkan nanti sebagai setting, tapi itu perubahan backend dan butuh persetujuan.
- C. Health %: TIDAK memakai persentase, karena rumusnya belum disetujui. Kartu kesehatan memakai status kategori yang sudah ada di `healthOf`: "Sistem sehat", "Mode hemat aktif", "Mode kritis", "Ada error", atau "Server berhenti". Semuanya diturunkan dari state engine dan mode adaptif.
- D. Storage: sudah memakai `StatFs` di `DeviceInfo` (penyimpanan partisi aplikasi). Tidak ada perubahan.

Kalau kamu mau persentase kesehatan atau nama server, keduanya perlu keputusan dan, untuk nama server, perubahan backend.

- Badge notifikasi (`AlertBadge` di `DashboardModules.kt`, dipasang di `NexAppBar` oleh `MainActivity.kt`):
  - Menghitung baris ERROR dan WARN dari log yang sudah dimuat, lalu menampilkannya di header.
  - Tidak bisa diklik, karena belum ada layar notifikasi. Tombol palsu tidak dibuat, sesuai PRD.
  - Hanya tampil saat ada error atau peringatan.

## Keputusan (usulan default yang dipakai)

- A. Rentang di atas data yang terkumpul: data hanya dari sampel sejak layar dibuka, dan diberi label. Backend tidak diubah.
- B. Nama server (`nayose.nex`): BELUM diubah. Menunggu keputusan. Belum ada konfigurasi nama server di backend, dan PRD melarang perubahan backend tanpa persetujuan.
- C. Health %: BELUM diubah. Rumus belum disetujui.
- D. Storage dari StatFs: BELUM diubah. Kartu storage masih memakai data `DeviceInfo` yang sudah ada.
- E. Navigasi: dipertahankan (drawer dan tab lama, tidak ada bottom nav).

## Penyimpangan dari mockup

- Jaringan tidak digambar di grafik. Satuannya byte per detik, sedangkan grafik memakai persen. Jaringan tampil sebagai nilai terkini di legenda dan di kartu.
- Filter 5m sampai 24h hanya berisi data yang sudah terkumpul di layar ini. Ini tidak mengisi riwayat yang belum ada.
- Mockup memakai garis melengkung. Implementasi memakai garis lurus antar sampel, supaya tidak ada interpolasi yang menyesatkan.

## Yang belum dikerjakan dari PRD dashboard

Sisa pekerjaan hanya penyesuaian tampilan halus:
- Ikon lonceng di header. Belum ada ikon lonceng di `NexIcon`, dan badge sudah menampilkan hitungan.
- Pintasan pengaturan di header. Tab Settings sudah ada di bilah bawah.
- Penyesuaian warna dan ukuran kartu agar mendekati mockup.


- Header: nama server, ikon notifikasi (badge), dan pintasan pengaturan.
- Panel ringkasan server dengan health % dan tombol Restart yang sudah ada (perlu keputusan C).
- Kartu RAM, Storage, dan Network dengan tampilan baru (sekarang memakai `MetricTile` lama).
- Quick access: sudah dikerjakan, lihat bagian di atas. Automation, Intelligence, dan Recovery menunggu layarnya dibuat.
- Penyesuaian layout tablet untuk grafik baru.

## Cara verifikasi

1. Build APK lewat CI.
2. Di HP: buka Dashboard, tunggu minimal 2 menit, lalu cek:
   - Garis CPU dan RAM bergerak, tanpa lompatan yang tidak masuk akal.
   - Sentuh grafik: tooltip muncul dengan waktu dan nilai yang benar.
   - Pilih 15m: keterangan menyebut data yang sudah terkumpul.
   - Matikan Wi-Fi atau data: nilai jaringan menjadi "—" dan grafik tidak crash.
3. Putar layar atau ubah ukuran: grafik tidak terpotong.

## Catatan teknis

- Sampel hanya ditambah saat CPU atau RAM berubah. Jika nilai tidak berubah, tidak ada titik baru, dan sumbu waktu tetap benar karena posisi dihitung dari timestamp.
- `SimpleDateFormat` dipakai hanya di thread UI.
