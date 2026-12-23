# Rencana Fase 5: Network dan Device Hub

Status: backend diterapkan. Android (HubScreen, HubClient, NsdManager, layar pairing) belum dikerjakan.

## Yang sudah ada

- Tabel `devices` di `auth.rs` untuk klien yang login ke satu server (status pending, approved, revoked). Ini BUKAN registry beberapa NEX.
- `requests.rs`: log request di memori, bisa dipakai sebagai dasar riwayat koneksi.
- API perangkat: `/api/devices`, approve, revoke, dan kebijakan persetujuan.
- Android: alamat Wi-Fi, alamat Tailscale (`TailscaleAddress.kt`), dan layar LAN (`LanAddress.kt`).
- `LanDiscovery.kt` ada di proyek. Cakupannya perlu diperiksa sebelum mengandalkannya.

## Kekurangan terhadap PRD Fase 5

1. Tidak ada registry beberapa instalasi NEX. Nama tabel `devices` sudah dipakai, jadi tabel baru perlu nama lain, misalnya `hub_nodes`.
2. Tidak ada pairing antar-NEX. Tidak ada token khusus untuk hub.
3. Tidak ada riwayat koneksi yang tersimpan. Log request hilang saat restart.
4. Tidak ada dashboard jarak jauh.

## Keputusan yang perlu dipilih

1. **Menyimpan kredensial tiap NEX di hub.** Hub harus memegang token untuk memanggil NEX lain. Token ini tidak bisa di-hash seperti sesi.
   - (a) Disimpan di SQLite dengan enkripsi. Kuncinya perlu disimpan terpisah, dan di Android kunci bisa disimpan di Android Keystore.
   - (b) Disimpan di Android Keystore saja, tanpa di database Rust.
   Usulan: (b). Kredensial hanya hidup di sisi Android, dan backend hanya menyimpan daftar node tanpa token.

2. **Siapa yang memanggil NEX lain.** Membuat Rust memanggil HTTP butuh dependensi baru (misalnya `reqwest`). Di Android sudah ada `Net.kt`.
   Usulan: panggilan ke NEX lain dilakukan dari Android. Backend Rust hanya menyimpan daftar node dan riwayat.

3. **Akses jarak jauh.** PRD melarang membuka port publik otomatis.
   - (a) Tailscale saja. Pengguna memasang Tailscale sendiri di kedua perangkat.
   - (b) Relay sendiri. Ini butuh server di luar HP dan jauh lebih kompleks.
   Usulan: (a). Relay sendiri ditunda.

4. **Pairing.** Usulan: server menampilkan kode pairing 6 digit yang berlaku 2 menit. Hub memasukkan kode itu dan menerima token dengan izin baca saja.

5. **Riwayat koneksi.** Usulan: tabel `connection_history` di SQLite, berisi IP, waktu, dan jumlah request per jam, dibatasi 7 hari.

## Rencana file per file

### nex-core

- `src/hub.rs` (baru): tabel `hub_nodes` (id, name, base_url, last_seen_ms, status). Migrasi aditif. Tidak ada kolom token.
- `src/connections.rs` (baru): tabel `connection_history` dan pembersihan otomatis.
- `src/auth.rs`: pairing code (generate, verifikasi, kedaluwarsa 2 menit). Token pairing dengan izin baca saja.
- `src/http/mod.rs`: route `/api/hub/nodes` (list, tambah, hapus), `/api/hub/pair` (buat kode), dan `/api/network/history`.
- `tests/hub.rs`, `tests/pairing.rs`: tes registry, kode kedaluwarsa, dan izin baca saja.

### nex-android

- `HubScreen.kt` (baru): daftar NEX, status tiap node, dan tombol tambah.
- `HubClient.kt` (baru): panggilan HTTP ke NEX lain, dengan timeout 5 detik dan token dari Android Keystore.
- `LanDiscovery.kt`: periksa apakah sudah memakai NsdManager. Jika belum, tambahkan discovery `_nex._tcp` dengan NsdManager.
- `SecurityScreen.kt`: tampilkan kode pairing.

### dokumen

- `README.md`, `docs/UPGRADE-IMPACT.md` diperbarui setelah CI hijau.

## Di luar Fase 5

- Relay sendiri dan akses publik.
- Sinkronisasi data antar-NEX.
- Kontrol service di NEX lain. Itu masuk Fase 7 App Center.

## Risiko

- Tailscale harus dipasang pengguna. Kalau tidak terpasang, akses jarak jauh tidak tersedia, dan ini perlu dijelaskan di aplikasi.
- Baterai HP server bisa habis kalau hub sering melakukan polling. Usulan: polling tiap 60 detik, dan dihentikan saat baterai di bawah 20% dan tidak dicas.
- Tanpa `cargo` di sini, perubahan Rust diverifikasi lewat CI.

## Pengujian yang diharapkan

- Tes registry, kode pairing kedaluwarsa, dan token baca saja.
- Di perangkat: dua NEX saling menemukan di LAN, pairing berhasil, dan status node terlihat di hub.
