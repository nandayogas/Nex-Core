# Rencana Fase 8: Home Automation

Status: keputusan sudah dijawab. Menunggu persetujuan rencana sebelum kode ditulis.
Prasyarat: Fase 7 selesai (sudah).

## Kondisi sekarang (audit)

- Belum ada penjadwal. Satu-satunya `interval` ada di `http/mod.rs` untuk snapshot WebSocket.
- Belum ada webhook.
- `backup.rs` punya `export` dan `import` terenkripsi dengan password. Belum ada route HTTP untuk keduanya. Pemakaiannya dari Settings di Android.
- Tokio memakai fitur `full`, jadi task terjadwal bisa dibuat tanpa dependensi baru.

## Yang masuk Fase 8

1. **Penjadwal.** Tabel `automations` (aditif): id, nama, jenis (`schedule` atau `webhook`), aksi, interval, aktif, waktu jalan terakhir, status terakhir. Tabel `automation_runs` menyimpan riwayat, dibatasi 100 baris terbaru.
2. **Aksi yang diizinkan.** Hanya dua, dan keduanya sudah ada di backend:
   - `backup`: ekspor data ke folder `backups/` di penyimpanan, dengan `backup::export`.
   - `restart_app`: restart aplikasi bawaan lewat `/api/apps`, sama dengan Fase 7.
3. **Pemicu.** Jadwal berbasis interval (minimal 5 menit). Webhook berupa `POST /api/automations/webhook/{id}` dengan header rahasia.
4. **Mode daya.** Di mode `critical`, penjadwal hanya menjalankan aksi `backup`, dan menunda aksi lain. Ini mengikuti mode adaptif dari Fase 2.

## Keputusan (sudah dijawab pemilik)

1. Password backup terjadwal: **disimpan di database** (password backup khusus, terpisah dari password admin). Risiko: perangkat yang dicuri bisa membuka backup. Ini diterima pemilik.
2. Webhook: **masuk Fase 8**.
3. Aksi: hanya `backup` dan `restart_app`.

## Keputusan yang perlu dipilih (catatan lama)

1. **Password backup terjadwal.** Backup terenkripsi butuh password, tetapi tidak ada yang mengetik password saat jadwal berjalan. Pilihan:
   - (a) Password backup khusus disimpan di database. Mudah, tetapi password tersimpan dalam bentuk yang bisa dibaca dari aplikasi.
   - (b) Backup terjadwal tidak terenkripsi. Tidak disarankan.
   - (c) Backup terjadwal hanya jalan selama admin sudah login dan password ada di memori. Aman, tetapi jadwal tidak jalan setelah server dimulai ulang.
2. **Webhook.** Ikut Fase 8 atau ditunda? Usulan: ikut, dengan rahasia yang disimpan sebagai hash, dan batas 60 permintaan per menit.
3. **Aksi lain.** Usulan: hanya dua aksi di atas. Menjalankan perintah shell tidak dimasukkan, karena tidak aman di Android non-root.

## Rencana file per file

### nex-core

- `src/automation.rs` (baru): `AutomationStore` (tabel `automations` dan `automation_runs`), fungsi murni `is_due(last_ms, interval_s, now_ms)` untuk diuji, dan pembatas jumlah (maksimal 20 automasi).
- `src/scheduler.rs` (baru): task Tokio yang tick tiap 30 detik. Menjalankan automasi yang jatuh tempo, menyimpan hasil ke `automation_runs`, dan menangkap error tanpa menghentikan task.
- `src/engine/mod.rs`: menyimpan `AutomationStore`, dan menjalankan scheduler saat server Running, berhenti saat Stopped.
- `src/http/mod.rs`:
  - `GET /api/automations`, `POST /api/automations` (SessionOnly), `POST /api/automations/toggle`, `POST /api/automations/delete`, `POST /api/automations/run` (jalan sekarang).
  - `GET /api/automations/runs` (riwayat).
  - `POST /api/automations/webhook/{id}` tanpa Bearer, tetapi wajib header `X-Nex-Secret` yang cocok dengan hash. Diberi rate limit.
  - Route baru di bawah `/api/automations/*` tidak mengubah route lama.
- `tests/automation.rs` (baru): tes `is_due`, tes webhook dengan rahasia salah (401), tes aksi `backup` menghasilkan file yang bisa diimpor lagi, dan tes batas riwayat 100.

### nex-android

- `AutomationScreen.kt` (baru): daftar automasi, status terakhir, tombol jalankan sekarang, aktif atau nonaktif, dan form buat automasi.
- `Tools.kt` atau navigasi: tambah tombol ke layar ini. Ini menyentuh navigasi yang sudah ada, jadi perlu hati-hati.

### web

- `web/index.html`: bagian Automasi sederhana, daftar dan tombol jalankan.

## Di luar Fase 8

- Perintah shell dan skrip buatan pengguna.
- Trigger berbasis kejadian (misalnya saat baterai rendah) selain jadwal dan webhook.
- Integrasi dengan layanan pihak ketiga.

## Risiko

- Scheduler hanya berjalan saat server Running. Saat Android mematikan proses di latar belakang, jadwal tertunda. Layar harus menampilkan waktu jalan terakhir supaya itu terlihat.
- Backup penuh bisa memakan ruang penyimpanan. Perlu batas jumlah file di `backups/` (usulan: 5 terbaru).
- Webhook membuka endpoint tanpa login. Karena itu hanya bisa memicu dua aksi, dan rahasianya tidak pernah ditampilkan ulang setelah dibuat.

## Pengujian yang diharapkan

- Tes `is_due` di berbagai batas (tepat jatuh tempo, belum, dan baru saja jalan).
- Tes webhook: rahasia benar, rahasia salah, dan rate limit.
- Tes backup terjadwal: file dibuat, dan bisa diimpor dengan password yang sama.
- Tes riwayat: lebih dari 100 hasil hanya menyisakan 100 baris terbaru.
- Tes regresi: route Fase 1 sampai 7 tetap sama.
