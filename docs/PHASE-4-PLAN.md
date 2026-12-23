# Rencana Fase 4: Photo Backup dan Recovery

Status: backend diterapkan. Galeri dan worker Android belum dikerjakan.

## Yang sudah ada

- `backup.rs`: ekspor dan impor terenkripsi untuk database, `storage/`, dan `tls/`. Ini backup seluruh server, belum khusus foto.
- `storage/mod.rs`: upload aman lewat file sementara `.nex-part`, dengan tujuan yang tidak boleh tertimpa.
- `shares.rs`: link unduh per file, sekarang tersimpan di database.
- Pencarian, analitik, dan pindah file dari Fase 3 (backend).

## Yang belum ada

- Tidak ada pembacaan galeri dari Android (MediaStore).
- Tidak ada tabel untuk foto, album, atau riwayat backup.
- Tidak ada penjadwal backup. Engine belum punya scheduler.
- Tidak ada deteksi duplikat.
- Tidak ada versi file saat file yang sama diunggah ulang.
- Galeri (grid foto dan thumbnail) belum ada.

## Keputusan yang perlu dipilih

1. **Sumber foto.** Di perangkat server, foto galeri sudah ada di HP itu sendiri. Membackupnya ke folder NEX hanya menggandakan data di HP yang sama. Pilihan:
   - (a) Foto dari perangkat lain di LAN, diunggah lewat browser atau aplikasi klien. Ini masuk akal untuk "backup".
   - (b) Foto dari galeri HP server, dicopy ke folder NEX secara manual atau terjadwal. Hanya berguna kalau folder NEX ada di kartu SD atau storage lain.
   Usulan: (a) sebagai sumber utama, dan (b) sebagai impor manual.

2. **Deteksi duplikat.** Hash SHA-256 untuk semua foto memakan waktu dan baterai di HP bekas. Usulan: cek dulu ukuran dan waktu ubah, lalu hash hanya jika cocok.

3. **Versi file.** Jika foto yang sama diunggah dengan isi berbeda, apakah versi lama disimpan? Usulan: simpan versi lama di `photos/.versions/` dengan batas 3 versi per foto.

4. **Penjadwal backup.** Usulan: pakai WorkManager di Android untuk backup terjadwal, dan backend hanya menerima unggahan. Backend tidak menjalankan penjadwal sendiri di tahap ini.

5. **Album.** Usulan: album = folder biasa di bawah `photos/`. Tidak ada tabel album terpisah.

## Rencana file per file

### nex-core

- `src/db.rs` atau modul baru `src/photos.rs`:
  - Tabel `photo_items` (id, path, sha256, size, taken_ms, created_ms) dan `photo_versions` (id, photo_id, path, sha256, size, created_ms).
  - Migrasi aditif (`CREATE TABLE IF NOT EXISTS`). Tidak ada perubahan tabel lama.
- `src/photos.rs`: unggah foto dengan validasi tipe (JPEG, PNG, HEIC, WEBP, MP4 hanya kalau disetujui), cek duplikat, simpan versi, dan daftar album.
- `src/http/mod.rs`: route baru di bawah `/api/photo/*`:
  - `POST /api/photo/upload?album=...`
  - `GET /api/photo/list?album=...&q=...`
  - `GET /api/photo/file?id=...`
  - `POST /api/photo/restore-version?id=...&version=...`
- `tests/photos.rs`: tes duplikat, versi, dan validasi tipe.

### nex-android

- `PhotoScreen.kt` (baru): grid foto dari backend, dengan pilihan album.
- `PhotoBackupWorker.kt` (baru): WorkManager, memakai batas baterai dari `PowerPolicy`.
- `MediaStoreReader.kt` (baru): membaca galeri HP. Hanya dipakai untuk impor manual atau opsi (b).

### dokumen

- `README.md` dan `docs/UPGRADE-IMPACT.md` diperbarui setelah CI hijau.

## Di luar Fase 4

- Pengenalan wajah dan pencarian berdasarkan isi foto (itu termasuk Fase 12 Local AI).
- Sinkronisasi dua arah.
- Thumbnail dan transcoding video (masuk Fase 6 Media).

## Risiko

- Unggah foto besar lewat HTTP di HP bekas bisa memakan RAM. `MAX_UPLOAD_BYTES` di storage saat ini 512 MB, perlu ditinjau untuk foto dan video.
- WorkManager bisa ditunda Android saat baterai rendah. Itu perilaku yang diharapkan, bukan bug.
- Tanpa `cargo` di sini, setiap perubahan Rust diverifikasi lewat CI.

## Pengujian yang diharapkan

- Tes Rust: validasi tipe, duplikat, versi, dan batas ukuran.
- Tes route dengan dan tanpa login.
- Di perangkat: unggah foto dari perangkat lain di LAN, cek duplikat, dan pulihkan versi.
