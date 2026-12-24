# Public Web Hosting: Phase 1 (Fondasi)

Status: SELESAI DI KODE, CI hijau. Status di layar Android sudah ditambahkan, belum diuji di perangkat. Phase 2 (Cloudflare Tunnel) belum dimulai.
Sumber: `docs/PUBLIC-HOSTING-AUDIT.md`, yang sudah disetujui.

## Yang ditambahkan (aditif)

Tabel baru, dibuat dengan `CREATE TABLE IF NOT EXISTS`. Tidak ada tabel atau data lama yang diubah atau dihapus.

- `site_public`: konfigurasi hostname publik per situs (`site`, `public_host`, `scheme`, `updated_at`). `public_host` unik, sehingga satu hostname hanya bisa dipakai satu situs.
- `site_deploy_events`: riwayat deploy (`site`, `source`, `status`, `message`, `created_at`). Dibatasi 1000 baris.

API baru (tidak ada endpoint lama yang berubah):
- `GET /api/hosting/status` (baca): listener, daftar situs dengan domain, kesiapan (`ready` = aktif dan punya domain), konfigurasi publik, jumlah kunjungan dari log, dan deploy terakhir.
- `GET /api/hosting/health` (baca): `status` (`ok`, `down`, atau `stopped`), listener, jumlah situs, situs aktif, dan situs tanpa domain.
- `POST /api/hosting/public` (sesi): body `name`, `public_host`, `scheme` (default `https`). Hanya menyimpan konfigurasi.
- `POST /api/hosting/public/remove` (sesi): body `name`.

Perubahan perilaku yang sudah ada:
- `SiteStore::delete` juga menghapus konfigurasi hostname publik situs tersebut. Ini mencegah hostname yatim.
- Deploy GitHub mencatat hasilnya ke `site_deploy_events`. Pencatatan gagal tidak menggagalkan deploy.

## Yang sengaja TIDAK dilakukan di Phase 1

- Tidak membuka port apa pun, termasuk 80 atau 443.
- Tidak membuat tunnel atau memanggil Cloudflare.
- Tidak mempublikasikan situs ke internet. `enabled` belum ada, karena belum ada yang bisa diaktifkan.
- Tidak mengubah sertifikat HTTPS.
- Tidak mengubah alur layar Android yang ada. Hanya menambahkan kartu status di atas daftar situs (`HostingStatus.kt`, dipanggil dari `WebHostingScreen.kt`).

## Cara verifikasi

1. Build CI dan `cargo test`. Tes baru: `tests/hosting_public.rs` dan `tests/hosting_status.rs`.
2. Tes migrasi (`reopening_an_existing_database_keeps_all_data`) memastikan data tidak hilang saat database dibuka ulang.
3. Di perangkat, setelah update: data situs dan domain tetap ada, dan situs masih bisa dibuka dari HP yang sama dan dari LAN.
4. `GET /api/hosting/status` dengan token harus berisi data nyata. Tanpa token harus 401.

## Catatan

- Hitungan kunjungan hanya dari log akses terbaru (maksimal 5000 baris di seluruh situs), bukan total sepanjang waktu.
- `ok` pada health berarti listener bisa dihubungi. Itu tidak menjamin setiap situs bisa diakses dari luar.
