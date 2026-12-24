# Rencana Fase 7: App Center dan Service Runtime

Status: rencana, menunggu persetujuan. Belum ada kode yang diubah.
Prasyarat: Fase 6 (Media Server) harus disetujui dulu. Saat ini kodenya ditulis tapi belum dikompilasi dan belum diuji (lihat `UPGRADE-IMPACT.md`).

## Kondisi sekarang (audit)

- `services.rs` hanya punya enam layanan bawaan tetap (`ServiceId`) dan satu flag `enabled` di tabel `services`.
- Status `running` di `services_list` dihitung dari `server_up && enabled`. Itu bukan pemeriksaan nyata. Layanan yang tidak benar-benar berjalan tetap bisa tampil "running".
- Tidak ada install, configure, update, atau uninstall.
- `UPGRADE-IMPACT.md` sudah mencatat ini sebagai pelanggaran PRD: "service sebagai flag database".

## Masalah utama: arti "install" di Android non-root

PRD meminta install, configure, start, stop, restart, update, dan uninstall. Di HP non-root, runtime seperti Node, Python, dan PHP sudah ditunda sejak audit. Tanpa paket nyata, tidak ada yang bisa di-install. Dan aturan "tanpa data palsu" melarang katalog tiruan.

Usulan yang saya ajukan (perlu persetujuan):

- **Layanan sebagai unit runtime Rust.** Setiap layanan punya task Tokio sendiri, handle untuk stop, dan probe nyata (misalnya cek listener TCP atau cek file). Start, stop, dan restart bekerja di proses yang sama.
- **Install berarti mengaktifkan modul bawaan.** Modul sudah ada di APK (web server, database, file server, media, hosting). Install hanya membuat instance dan konfigurasinya, tanpa unduhan dari internet.
- **Update dan uninstall terbatas.** Update berarti versi modul bawaan, dan hanya bisa dilakukan lewat rilis APK. Uninstall menghapus konfigurasi instance, bukan data pengguna. Data di folder storage tidak disentuh.
- **Tidak ada layanan pihak ketiga** (Node, Python, PHP, Docker). Ditunda sampai ada keputusan terpisah.

## Keputusan yang perlu dipilih

1. Apakah "install" cukup berarti mengaktifkan modul bawaan, atau ada kebutuhan lain?
2. Apakah update dan uninstall lewat APK saja sudah cukup?
3. Apakah layanan pihak ketiga (Node, Python, PHP) tetap ditunda?

## Rencana file per file

### nex-core

- `src/services.rs`:
  - Tabel `service_instances` (aditif): id, module, name, config_json, desired_state (running/stopped), created_ms, updated_ms. Tabel `services` lama tidak diubah dan dibaca sebagai sumber migrasi.
  - Struktur `RuntimeUnit` dengan `start`, `stop`, `restart`, dan `probe` yang nyata.
  - Status `running` berasal dari probe, bukan dari flag.
- `src/runtime.rs` (baru): supervisor. Menyimpan handle task dan kondisi terakhir per instance. Menangkap panic dan mencatat error ke `logs`. Restart otomatis dengan batas percobaan, bukan loop tanpa henti.
- `src/http/mod.rs`:
  - Route baru di bawah `/api/apps/*`: `GET /api/apps` (daftar dan status), `POST /api/apps/install`, `POST /api/apps/configure`, `POST /api/apps/start`, `POST /api/apps/stop`, `POST /api/apps/restart`, `POST /api/apps/update`, `POST /api/apps/uninstall`.
  - Route lama `/api/services*` tetap berjalan dan dipetakan ke instance bawaan. Tidak ada route yang dihapus.
- `src/logs.rs`: catat setiap aksi lifecycle (siapa, kapan, hasil).
- `tests/apps.rs` (baru): install, start, stop, restart, uninstall, status yang diukur lewat probe, dan route lama tetap jalan.
- `tests/services.rs`: tes lama harus tetap lulus tanpa diubah.

### nex-android

- `AppManagerScreen.kt`: daftar instance dengan tombol start, stop, restart, dan uninstall. Dialog konfirmasi untuk aksi merusak.
- `NativeBridge.kt` dan `Net.kt`: endpoint baru. Tidak mengubah pemanggilan lama.

### web

- `web/index.html`: tab Aplikasi dengan status hasil probe, tombol aksi, dan tanda waktu terakhir pemeriksaan.

### dokumen

- `README.md`, `docs/UPGRADE-IMPACT.md`, `docs/HANDOFF.md`, `CHECKLIST.md` diperbarui setelah CI hijau.
- Catatan: penomoran fase di `README.md` dan `CHECKLIST.md` memakai nomor lama dan berbeda dari PRD. Sebaiknya disejajarkan dengan PRD sebelum Fase 7 dimulai.

## Yang tidak masuk Fase 7

- Runtime Node, Python, PHP, dan Docker.
- Unduhan paket dari internet dan katalog layanan.
- Auto-update dari internet.
- Layanan yang berjalan saat aplikasi ditutup tanpa foreground service.

## Risiko

- Task Tokio yang tidak berhenti saat stop bisa menahan port. Setiap stop harus menunggu handle dengan batas waktu dan membebaskan listener.
- Android bisa menghentikan proses di latar belakang. Status harus selalu dari probe, dan layar harus menampilkan "tidak berjalan" bila probe gagal.
- Konfigurasi yang salah bisa membuat layanan gagal start. Start gagal harus dilaporkan dengan alasan, bukan diam.
- Tanpa `cargo` di sandbox, verifikasi kompilasi dan tes dilakukan di CI dan Termux.

## Pengujian yang diharapkan

- Tes siklus hidup: install lalu start lalu stop lalu uninstall, dan setiap langkah memakai probe nyata.
- Tes port: setelah stop, listener harus benar-benar lepas.
- Tes regresi: route `/api/services*` tetap memberi hasil lama.
- Tes data: uninstall tidak menghapus isi folder storage.
- Di perangkat: start dan stop dari Android, lalu cek status dari browser.
