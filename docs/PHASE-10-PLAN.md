# Fase 10: Advanced Hosting (rencana dan keputusan)

Status: backend selesai, belum dikompilasi di sandbox (akses crates.io ditolak). Belum diuji di CI atau di perangkat. UI Android belum dibuat.

Fase 9 (Security Center) dilewati atas permintaan pemilik proyek.

## Keputusan yang diambil

- **Deploy dari Git dilakukan lewat ZIP.** Arsip diunduh dari `codeload.github.com` lewat HTTPS dengan crate `ureq`. Tidak perlu memasang git di HP. Host dikunci ke satu alamat, sehingga tidak bisa diarahkan ke tempat lain.
- **Reverse proxy hanya ke `127.0.0.1`.** Port di bawah 1024 dan port server NEX sendiri ditolak.
- **Repo privat belum didukung.** Tidak ada token yang disimpan.
- **Deploy hanya manual.** Tidak ada deploy otomatis dari push.
- **Tidak ada perintah shell** yang dijalankan dari repo.

## Yang dibuat

### Banyak domain
- Tabel baru `site_domain` (hostname unik, satu situs bisa punya banyak hostname).
- Tabel `site_host` lama tidak diubah. Isinya disalin sekali ke `site_domain`, dan penanda `domain_migrated` di `site_meta` mencegah salinan ulang. Hostname yang sudah dilepas tidak kembali saat database dibuka ulang.
- `POST /api/sites/host` tetap bekerja, tetapi sekarang menggantikan semua hostname situs dengan satu hostname.
- Endpoint baru: `GET /api/sites/domains?name=`, `POST /api/sites/domains/add`, `POST /api/sites/domains/remove`.

### Reverse proxy
- Tabel baru `proxy_routes`: hostname, path prefix, port, status aktif. Batas 50 rute.
- Prefix terpanjang yang cocok menang. `/app` cocok dengan `/app` dan `/app/...`, tidak dengan `/apple`.
- Prefix `/api`, `/sites`, dan `/s` dicadangkan.
- Rute dicek di middleware host sebelum situs statis. Jika layanan Website Hosting nonaktif, rute ikut nonaktif.
- Endpoint: `GET /api/proxy`, `POST /api/proxy/create`, `POST /api/proxy/toggle`, `POST /api/proxy/delete`.

### Deploy dari GitHub
- `POST /api/sites/deploy` dengan body `{"name", "repo": "owner/nama", "branch": "main"}`. Hanya sesi login.
- Batas: 50 MiB arsip, 200 MiB isi, 5000 file. Symlink dan path yang keluar dari situs dilewati atau ditolak.
- Folder teratas dari arsip GitHub dibuang. File dengan nama sama ditimpa, file lain di folder situs tidak dihapus.
- Penulisan memakai file sementara `.nex-part` lalu di-rename, sehingga tidak ada file setengah jadi yang bisa diunduh.

## Batasan yang diketahui

- Proxy membaca request dan respons penuh ke memori. Tidak ada streaming, dan WebSocket tidak diteruskan.
- Upstream dibaca sebagai HTTP/1.0. Respons yang memakai chunked dari server yang memaksa HTTP/1.1 bisa tampil salah.
- Proxy belum punya log akses di tabel situs. Yang tercatat hanya log aplikasi (metode, path tanpa query, status).
- Deploy memblokir satu thread khusus selama unduhan, sampai 120 detik.
- Deploy tidak menghapus file lama. Repo yang menghapus file tidak akan menghapusnya dari situs.
- Repo privat dan branch selain `main` yang tidak ada akan gagal dengan pesan yang jelas.

## Yang belum

- UI Android untuk domain, proxy, dan deploy.
- Uji di CI dan di perangkat.
- Layanan web dashboard untuk fitur ini.

## Tes

- Unit: aturan prefix, pencocokan prefix, parse respons, validasi rute, aturan repo dan branch, ekstraksi ZIP (`src/proxy.rs`, `src/deploy.rs`).
- Integrasi: banyak domain, set_host lama, migrasi satu kali (`tests/hosting.rs`), forwarding ke server TCP palsu dan port tertutup.
- Belum ada tes deploy end-to-end ke GitHub. Butuh jaringan dan repo publik.
