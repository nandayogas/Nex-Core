//! Ekspor dan impor backup NEX VPS.
//! Isi backup: `nex.db` (snapshot konsisten), folder `storage/`, dan `tls/`.
//! Berkas backup berupa zip terenkripsi AES-256 dengan password.
//!
//! Impor menimpa data yang ada. Pemanggil wajib menghentikan server sebelum impor.

use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;
use zip::{write::FileOptions, AesMode, CompressionMethod, ZipArchive, ZipWriter};

pub const FORMAT_VERSION: u64 = 1;
const DB_FILE: &str = "nex.db";
const MANIFEST: &str = "backup.json";
const STORAGE_DIR: &str = "storage";
const TLS_DIR: &str = "tls";
const STAGING_DIR: &str = "restore-tmp";

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("kesalahan berkas: {0}")]
    Io(#[from] io::Error),
    #[error("kesalahan database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("kesalahan zip (password salah atau berkas rusak): {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("berkas backup tidak valid: {0}")]
    Invalid(String),
}

/// Membuat backup terenkripsi dari folder data (`filesDir` aplikasi) ke `dest`.
/// Aman dijalankan saat server aktif: database disalin lewat snapshot konsisten.
pub fn export(data_dir: &Path, dest: &Path, password: &str) -> Result<(), BackupError> {
    let db = data_dir.join(DB_FILE);
    if !db.is_file() {
        return Err(BackupError::Invalid("database nex.db tidak ditemukan".into()));
    }
    let snapshot = data_dir.join("backup-snapshot.tmp");
    let _ = fs::remove_file(&snapshot);
    {
        let conn = Connection::open(&db)?;
        conn.execute("VACUUM INTO ?1", [snapshot.to_string_lossy().as_ref()])?;
    }
    let result = write_zip(data_dir, &snapshot, dest, password);
    let _ = fs::remove_file(&snapshot);
    result
}

/// Memulihkan backup dari `src` ke folder data `data_dir`.
/// Semua berkas diekstrak ke folder sementara dulu. Data lama hanya diganti jika ekstraksi berhasil.
pub fn import(src: &Path, data_dir: &Path, password: &str) -> Result<(), BackupError> {
    let mut archive = ZipArchive::new(fs::File::open(src)?)?;
    check_manifest(&mut archive, password)?;

    let staging = data_dir.join(STAGING_DIR);
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    if let Err(e) = extract_all(&mut archive, &staging, password) {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    if !staging.join(DB_FILE).is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(BackupError::Invalid("backup tidak berisi nex.db".into()));
    }
    let swapped = swap_in(&staging, data_dir);
    let _ = fs::remove_dir_all(&staging);
    swapped
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn write_zip(data_dir: &Path, snapshot: &Path, dest: &Path, password: &str) -> Result<(), BackupError> {
    let mut zip = ZipWriter::new(fs::File::create(dest)?);
    let opts = FileOptions::<()>::default()
        .compression_method(CompressionMethod::Deflated)
        .with_aes_encryption(AesMode::Aes256, password);

    let manifest = format!(
        "{{\"app\":\"nex-vps\",\"format\":{FORMAT_VERSION},\"created_ms\":{}}}",
        now_ms()
    );
    zip.start_file(MANIFEST, opts)?;
    zip.write_all(manifest.as_bytes())?;

    add_file(&mut zip, snapshot, DB_FILE, opts)?;
    add_tree(&mut zip, &data_dir.join(STORAGE_DIR), STORAGE_DIR, opts)?;
    add_tree(&mut zip, &data_dir.join(TLS_DIR), TLS_DIR, opts)?;
    zip.finish()?;
    Ok(())
}

fn add_file<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    src: &Path,
    name: &str,
    opts: FileOptions<'_, ()>,
) -> Result<(), BackupError> {
    zip.start_file(name, opts)?;
    let mut f = fs::File::open(src)?;
    io::copy(&mut f, zip)?;
    Ok(())
}

fn add_tree<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    opts: FileOptions<'_, ()>,
) -> Result<(), BackupError> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        // Berkas upload yang belum selesai tidak ikut dibackup.
        if name.ends_with(".nex-part") {
            continue;
        }
        let path = entry.path();
        let inside = format!("{prefix}/{name}");
        if path.is_dir() {
            add_tree(zip, &path, &inside, opts)?;
        } else {
            add_file(zip, &path, &inside, opts)?;
        }
    }
    Ok(())
}

fn check_manifest(archive: &mut ZipArchive<fs::File>, password: &str) -> Result<(), BackupError> {
    let mut text = String::new();
    {
        use std::io::Read;
        let mut entry = archive.by_name_decrypt(MANIFEST, password.as_bytes())?;
        entry.read_to_string(&mut text)?;
    }
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| BackupError::Invalid("manifest tidak bisa dibaca".into()))?;
    if json.get("app").and_then(|v| v.as_str()) != Some("nex-vps") {
        return Err(BackupError::Invalid("bukan backup NEX VPS".into()));
    }
    if json.get("format").and_then(|v| v.as_u64()) != Some(FORMAT_VERSION) {
        return Err(BackupError::Invalid("versi format backup tidak didukung".into()));
    }
    if !archive.file_names().any(|n| n == DB_FILE) {
        return Err(BackupError::Invalid("backup tidak berisi nex.db".into()));
    }
    Ok(())
}

/// Hanya menerima nama di bawah `nex.db`, `storage/`, atau `tls/`.
/// Path yang mengandung `..` atau path absolut ditolak (mencegah zip slip).
fn safe_relative(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let first = path.components().next()?.as_os_str().to_str()?;
    let allowed = name == DB_FILE || first == STORAGE_DIR || first == TLS_DIR;
    if allowed {
        Some(path.to_path_buf())
    } else {
        None
    }
}

fn extract_all(archive: &mut ZipArchive<fs::File>, staging: &Path, password: &str) -> Result<(), BackupError> {
    for i in 0..archive.len() {
        let mut entry = archive.by_index_decrypt(i, password.as_bytes())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name == MANIFEST {
            continue;
        }
        let rel = safe_relative(&name)
            .ok_or_else(|| BackupError::Invalid(format!("nama berkas tidak diizinkan: {name}")))?;
        let out_path = staging.join(&rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&out_path)?;
        io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Mengganti data lama dengan hasil ekstraksi. Folder `storage` dan `tls` hanya diganti
/// jika backup memang berisi folder itu, supaya data lain tidak terhapus diam-diam.
fn swap_in(staging: &Path, data_dir: &Path) -> Result<(), BackupError> {
    // Berkas WAL dan SHM milik database lama. Tidak boleh tercampur dengan database baru.
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(data_dir.join(format!("{DB_FILE}{suffix}")));
    }
    let db_dst = data_dir.join(DB_FILE);
    if db_dst.exists() {
        fs::remove_file(&db_dst)?;
    }
    fs::rename(staging.join(DB_FILE), &db_dst)?;

    for dir in [STORAGE_DIR, TLS_DIR] {
        let src = staging.join(dir);
        if !src.is_dir() {
            continue;
        }
        let dst = data_dir.join(dir);
        if dst.exists() {
            fs::remove_dir_all(&dst)?;
        }
        fs::rename(&src, &dst)?;
    }
    Ok(())
}
