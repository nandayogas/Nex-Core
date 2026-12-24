# HANDOFF: NEX HOME SERVER

Dokumen ini untuk siapa pun (manusia atau AI) yang melanjutkan pekerjaan.
Baca `docs/PRD.md` dulu, lalu bagian ini, lalu `CHECKLIST.md` untuk status per fase.

## Inti pekerjaan

Ini upgrade dari NEX CORE yang sudah ada, bukan aplikasi baru. Fitur, kode, database, dan API lama harus tetap ada dan tetap jalan. Fitur baru ditambahkan per fase, dan modul lama diperkuat atau didesain ulang sesuai UI standar. Tidak ada yang dibangun ulang dari nol.

## Aturan kerja (dari PRD, wajib diikuti)

Core rules, dari PRD bagian 2:

1. Jangan membangun ulang dari nol. Jangan mengganti tech stack tanpa persetujuan.
2. Jangan menghapus fitur atau data pengguna. Jangan mereset database.
3. Migrasi database hanya aditif (`CREATE TABLE IF NOT EXISTS`, atau `ALTER TABLE ADD COLUMN` jika kolom belum ada).
4. Tidak ada data palsu atau fungsi tiruan. Semua tombol harus menjalankan operasi nyata.
5. Setiap fitur harus diuji.
6. Tidak ada deployment otomatis.
7. Satu fase dalam satu waktu. Tunggu persetujuan pemilik sebelum lanjut ke fase berikutnya.

Mandatory workflow, dari PRD bagian 8:

1. Periksa source yang ada.
2. Buat inventaris arsitektur dan fitur.
3. Catat fitur yang belum ada atau rusak.
4. Buat rencana file per file (`docs/PHASE-N-PLAN.md`).
5. Tunggu persetujuan.
6. Kerjakan fase yang disetujui.
7. Jalankan tes dan regression check.
8. Laporkan file yang berubah, fitur, dan hasil tes.
9. Tunggu persetujuan sebelum lanjut.

Definition of Done, dari PRD bagian 9. Fase dianggap selesai hanya jika semuanya terpenuhi:

- Backend berjalan.
- UI berjalan.
- Integrasi database berjalan.
- Fitur lama tetap utuh.
- Penanganan error berjalan.
- Tes lolos.
- Batasan didokumentasikan.

Aturan tambahan dari pengalaman sebelumnya:

- Status tidak boleh palsu. Service hanya "ok" kalau benar-benar diperiksa. Fitur hanya dianggap selesai setelah tes lolos dan teruji di perangkat.
- Saat menyalin file ke repo, salin hanya file yang berubah. Jangan timpa seluruh repo dari zip.

## Lingkungan

- Kode Rust tidak bisa dikompilasi di sandbox AI, karena akses ke crates.io ditolak. Verifikasi kompilasi dan tes dilakukan CI (`.github/workflows/build.yml`) dan di Termux (`CARGO_BUILD_JOBS=1 cargo test`).
- Pemilik hanya punya Termux di HP. Build APK lewat GitHub Actions.

## Status per fase (ringkas)

Rincian per item ada di `CHECKLIST.md`.

| Fase PRD | Status | Catatan |
|---|---|---|
| 1. Audit & Stabilization | Sebagian | Verifikasi fitur lama di perangkat belum dilakukan. |
| 2. Dashboard & Adaptive Core | Sebagian | Dashboard Android: CPU persen, uptime, koneksi aktif belum ada. |
| 3. Advanced NAS & Storage | Sebagian | Layar Android belum diuji. Preview, filter jenis, izin per file, folder SAF belum. |
| 4. Photo Backup & Recovery | Sebagian | Dedup dua tahap, WorkManager, backup terjadwal belum. |
| 5. Network & Device Hub | Sebagian | HubScreen, klien hub, penemuan `_nex._tcp` di LAN belum. |
| 6. Media Server | Kode direvisi, belum lolos CI | `src/media.rs`, `src/http/mod.rs`, `tests/media.rs`. Detail di `docs/PHASE-6-PLAN.md`. |
| 7. App Center & Service Runtime | Selesai. Lolos CI dan diuji di perangkat. Batasan dicatat di CHECKLIST. | `src/services.rs`, `src/http/mod.rs` (`apps_*`), `tests/apps.rs`. Rencana: `docs/PHASE-7-PLAN.md`. |
| 8. Home Automation | Backend selesai, belum lolos CI. Layar Android dan web belum. | `src/automation.rs`, `src/scheduler.rs`, `src/http/mod.rs` (`automations_*`), `tests/automation.rs`. |
| 9. Security Center | Sebagian | Security Center Android, audit log, HTTPS, otorisasi perangkat belum. |
| 10. Advanced Hosting | Backend selesai, belum diuji | Banyak domain, reverse proxy, deploy ZIP GitHub. UI Android dan uji perangkat belum. |
| 11. Local AI Intelligence | Belum | |
| 12. Production Release | Sebagian | Tes regresi, dokumentasi instalasi, panduan backup belum. |

## Keputusan yang masih menunggu pemilik

1. Fase 6 sudah disetujui pemilik, tetapi belum lolos CI.
2. Fase 7: "install" berarti modul bawaan APK (sudah disetujui). Konfigurasi per modul dan unduhan paket belum diputuskan.
3. Backup terjadwal: di Fase 8 (Automation) atau Fase 4 (Recovery).
4. Dedup foto dengan cek ukuran dan waktu ubah dulu, lalu hash bila cocok (usulan Fase 4).

## Catatan teknis penting

- `ok` untuk service berbasis listener (Web Server, API Server, File Server, Website Hosting) berarti TCP connect ke alamat bind berhasil dalam 500 ms dan engine sedang Running. Ini bukan jaminan setiap route berfungsi.
- Rate limit disimpan di memori dan direset saat server berhenti. Batas ini dipakai bersama semua engine dalam satu proses. Tes di `tests/rate_limit.rs` memakai IP loopback yang sama, jadi urutan tes tidak boleh diubah sembarangan.
- Login lockout (5 salah, kunci 60 detik) tetap berlaku di `auth.rs`. Rate limit ini lapisan tambahan.
- Tiket media (`/api/media/stream`, `poster`, `subtitle`) terikat ke sesi login. API token tidak bisa membuat tiket, dan tiket dicabut saat logout. Tiket terlihat di riwayat browser dan berlaku 4 jam.
- Logger hanya mencatat path request, tanpa query string.
- Tabel `devices` untuk klien. Jangan membuat tabel lain dengan nama itu.

## Langkah berikutnya

1. Push revisi Fase 6 dan tunggu CI hijau (tab Actions). Kirim log error ke pengembang kalau ada yang merah.
2. Jalankan tes Rust di Termux: `cd nex-core && CARGO_BUILD_JOBS=1 cargo test`.
3. Uji Fase 2 di perangkat: baterai dan suhu tampil dan berubah saat dicas, serta fallback saat sysfs tidak bisa dibaca.
4. Fase 7: setelah CI hijau, ubah layar App Manager Android ke `/api/apps` dan tambahkan kontrol install, uninstall, start, stop, restart.

## Redesign dashboard

Lihat `docs/DASHBOARD-REDESIGN.md`. Grafik monitoring selesai di kode, bagian lain belum.
- Akses cepat dashboard (`DashboardModules.kt`, pemetaan di `MainActivity.kt`): selesai di kode, belum CI. Modul tanpa layar sengaja dilewati.
- Panel layanan dashboard (`DashboardServices.kt`): selesai di kode, belum CI. Butuh login admin di panel, sama seperti layar lain.
- Kartu aktivitas dashboard (level dari engine, hitungan error dan peringatan): selesai di kode, belum CI.
- Header dan ringkasan server dashboard: BELUM. Menunggu keputusan B (nama server) dan C (rumus health).
- Header dan ringkasan server: sudah ada di hero dan kartu kesehatan. Keputusan B dan C diselesaikan tanpa data karangan (lihat `docs/DASHBOARD-REDESIGN.md`).
- Sisa dashboard: ikon notifikasi dengan badge (perlu sentuh MainActivity) dan penyesuaian tampilan.
- Badge notifikasi di header (`AlertBadge`): selesai di kode, belum CI. Menghitung ERROR dan WARN dari log yang dimuat.
- Redesign dashboard: SELESAI secara fungsi. Sisa hanya penyesuaian tampilan halus.
- Public Web Hosting Phase 1 (`docs/PUBLIC-HOSTING.md`): backend selesai di kode, belum CI. Tabel `site_public` dan `site_deploy_events`, endpoint status, health, dan konfigurasi publik.
- Public Web Hosting Phase 1: status di layar Android BELUM dikerjakan. Akan dikerjakan setelah CI hijau.
- Public Web Hosting Phase 2 (Cloudflare Tunnel): belum dimulai. Menunggu spike cloudflared di Android ARM64.
- Spike cloudflared (`docs/CLOUDFLARED-SPIKE.md`): dokumen dan langkah uji sudah siap, BELUM dijalankan. Harus diuji di perangkat. Hasilnya menentukan Phase 2.
- Public Web Hosting Phase 1: CI hijau. Kartu status hosting di layar Web Hosting Android (`HostingStatus.kt`): selesai di kode, belum diuji di perangkat.
