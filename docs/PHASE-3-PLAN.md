# Rencana Fase 3: Advanced NAS dan Storage

Status: backend dan kode Android sudah ditulis. Belum ada yang dikompilasi di sandbox. Perlu `cargo test`, build APK, dan uji di perangkat sebelum fase dianggap selesai. Keputusan 1 sampai 3 di bawah dipakai dengan usulan default, menunggu persetujuan pemilik.

## Yang sudah ada

- `storage/mod.rs`: list, buat folder, upload (dengan file sementara `.nex-part`), unduh, ganti nama, salin, hapus, dan total pemakaian. Path dijaga dari `..` dan pemakaian `.nex-part` ditolak.
- `FileEntry` berisi nama, jenis, ukuran, dan waktu ubah.
- `shares.rs`: link unduh dengan masa berlaku, bisa dicabut. Data link hanya di memori.
- Android: urutan berdasarkan nama atau ukuran, dan pencarian nama di layar File Manager.
- `FilePreview.kt`: preview dasar.

## Kekurangan terhadap PRD Fase 3

1. Pemindahan file belum punya operasi sendiri. Di Android belum ada tombol pindah.
2. Pencarian hanya di sisi Android, tidak di API. Klien LAN dan web tidak bisa mencari.
3. Analitik storage hanya satu angka total. Tidak ada rincian per folder.
4. Link sharing hilang saat server berhenti.
5. Izin file belum ada. Belum ada aturan baca saja atau tulis per link.
6. Storage eksternal (kartu SD, flashdisk OTG) belum didukung.

## Rencana file per file

### nex-core

- `src/storage/mod.rs`:
  - `search(rel, query, limit)`: cari nama secara rekursif, tanpa membedakan huruf besar kecil, dibatasi jumlah hasil dan kedalaman.
  - `move_item(from, to)`: pindah file atau folder. Pakai `rename` yang sudah ada. Tolak jika tujuan sudah ada.
  - `analytics(rel)`: ukuran per folder anak, diurutkan dari terbesar, dibatasi 500 entri teratas. Total tetap mencakup semua entri.
  - Tes untuk setiap fungsi di `tests/storage.rs`.
- `src/http/mod.rs`: route baru, route lama tidak diubah:
  - `GET /api/storage/search?q=&path=`
  - `GET /api/storage/analytics?path=`
  - `POST /api/storage/move`
- `src/shares.rs` (opsional, bergantung keputusan di bawah): simpan link ke SQLite lewat tabel `storage_shares`, dengan migrasi aditif.
- `tests/files_http.rs`: tes route baru, termasuk penolakan tanpa login.

### nex-android

- `FileManagerScreen.kt`: tombol pindah, panel analitik per folder, dan pencarian yang memakai endpoint baru.
- `FilePreview.kt`: preview gambar dan teks dengan batas ukuran.
- `ShareDialog.kt`: pilihan masa berlaku dan mode baca saja (jika disetujui).
- Storage eksternal: di Android lewat Storage Access Framework, tanpa mengubah engine Rust. Lihat keputusan 3.

### dokumen

- `README.md` dan `docs/UPGRADE-IMPACT.md` diperbarui setelah CI hijau.

## Keputusan yang perlu dipilih

1. **Link sharing disimpan ke database atau tetap di memori?**
   Disimpan ke database: link bertahan setelah server restart. Ini sesuai PRD.
   Tetap di memori: lebih sederhana, tapi link hilang saat restart.
   Usulan: simpan ke database.

2. **Izin file.**
   Aplikasi ini hanya punya satu admin, jadi izin per pengguna belum berarti.
   Usulan: izin per link, yaitu baca saja atau baca dan tulis. Link tulis tidak diizinkan di Fase 3.

3. **Storage eksternal.**
   Engine Rust tidak bisa membaca URI SAF secara langsung.
   Usulan: Fase 3 hanya memasang folder SAF di aplikasi Android sebagai sumber read-only. Akses LAN ke storage eksternal ditunda.

## Di luar Fase 3

- Pencarian di web dashboard. Dashboard web belum punya pengelola file.
- Pengelolaan izin per pengguna.
- Sinkronisasi dua arah dengan cloud.

## Pengujian yang diharapkan

- Tes Rust untuk search, move, dan analitik, termasuk kasus `..` dan nama yang sudah ada.
- Tes route baru dengan dan tanpa auth.
- Di perangkat: pindah file, cari file, dan lihat rincian folder.
