# Upgrade Impact Report: NEX HOME SERVER

Dokumen ini dibuat dari audit read-only repo. Status diperbarui setiap fase selesai.

## Kondisi awal (audit)

- Rust core: 11 modul di `nex-core/src`, sekitar 4.600 baris, 23 file tes.
- API: sekitar 50 route dengan pola datar (`/api/files/*`, `/api/sites/*`). PRD meminta grup `/api/<modul>/*`. Route lama dipertahankan.
- Android: sekitar 25 file Compose dan `ServerService`.
- Tabel SQLite: `kv`, `admin`, `sessions`, `api_tokens`, `devices`, `auth_settings`, `sites`, `site_access`, `site_host`, `services`, `logs`.

## Status per modul

| Modul | Status | Catatan |
|---|---|---|
| 01 Dashboard | Sebagian besar ada | Traffic jaringan masih di SharedPreferences, belum di backend. |
| 02 Storage | Sebagian besar ada | Belum ada search, move, analytics, izin per file, dan akses SAF. |
| 03 Photo | Belum ada | |
| 04 Media | Belum ada | Transcoding bergantung perangkat. |
| 05 Network | Sebagian | Belum ada riwayat koneksi dan monitoring traffic di backend. |
| 06 Device Hub | Belum sesuai PRD | Tabel `devices` saat ini untuk klien, bukan registry beberapa instalasi. |
| 07 App Center | Belum sesuai PRD | `services` hanya flag database. Perlu lifecycle runtime nyata. |
| 08 Automation | Belum ada | |
| 09 Security | Sebagian besar ada | Belum ada audit event dan rate limiting. |
| 10 Recovery | Sebagian | Backup terenkripsi sudah ada. Belum ada backup terjadwal dan riwayat. |
| 11 Hosting | Sebagian | Belum ada reverse proxy, deploy Git, dan runtime dinamis. |
| 12 Intelligence | Belum ada | |

## Konflik yang perlu diputuskan

1. Nama tabel `devices`: PRD dan kode saat ini memakai nama yang sama untuk hal berbeda. Usulan: `hub_devices` untuk Device Hub.
2. Service sebagai flag database: melanggar PRD. Harus diganti lifecycle runtime.
3. Runtime Node, Python, PHP di Android tanpa root: ditunda.
4. Alpine ARM64 dan Local AI: fase akhir.

## Log perubahan

### Fase 1, Stabilisasi (berjalan)

- Menghapus folder `src/` di root yang tidak dipakai build.
- `.gitignore` mengabaikan `*.jks`, `*.b64`, dan `keystore.properties`.
- Menambah dokumen ini dan memperbarui `README.md`.
- Belum dikerjakan: sinkronisasi versi (`Cargo.toml` 0.11.1, Android 0.6.0), dan verifikasi fitur lama di perangkat.

### Fase 2 sampai 12

Belum dimulai. Menunggu persetujuan per fase.
