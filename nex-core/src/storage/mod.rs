//! Penyimpanan file pribadi. Semua path dibatasi di dalam satu folder root.

use std::{
    ffi::OsStr,
    fs,
    io,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

/// Akhiran file sementara saat upload. Nama dengan akhiran ini dicadangkan:
/// tidak bisa dibuat pengguna dan disembunyikan dari daftar file.
pub const PART_SUFFIX: &str = ".nex-part";

/// Batas ukuran satu file upload. Nilai ini nanti bisa mengikuti kelas perangkat.
pub const MAX_UPLOAD_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub kind: &'static str,
    pub size: u64,
    pub modified_ms: u128,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StorageError {
    InvalidPath,
    NotFound,
    NotDirectory,
    IsDirectory,
    AlreadyExists,
    NotEmpty,
    TooLarge,
    Aborted,
    Io(String),
}

#[derive(Debug)]
pub struct Storage {
    root: PathBuf,
    /// Menjaga cek "tujuan sudah ada" dan pemindahan file tidak disela upload lain.
    commit_lock: Mutex<()>,
}

fn io_err(e: io::Error) -> StorageError {
    StorageError::Io(e.to_string())
}

fn check_name(name: &OsStr) -> Result<(), StorageError> {
    let s = name.to_string_lossy();
    if s.ends_with(PART_SUFFIX) || s.chars().any(|c| c.is_control()) {
        return Err(StorageError::InvalidPath);
    }
    Ok(())
}

impl Storage {
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self {
            root: fs::canonicalize(root)?,
            commit_lock: Mutex::new(()),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Mengubah path relatif (misalnya \"foto/2026\") menjadi path absolut di dalam root.
    /// Path yang keluar dari root (\"..\", path absolut, atau symlink ke luar) ditolak.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, StorageError> {
        if rel.contains('\0') {
            return Err(StorageError::InvalidPath);
        }
        let mut out = self.root.clone();
        for comp in Path::new(rel).components() {
            match comp {
                Component::Normal(part) => out.push(part),
                Component::CurDir => {}
                _ => return Err(StorageError::InvalidPath),
            }
        }
        if out.exists() {
            let canon = fs::canonicalize(&out).map_err(io_err)?;
            if !canon.starts_with(&self.root) {
                return Err(StorageError::InvalidPath);
            }
        }
        Ok(out)
    }

    /// Isi satu folder. Folder dulu, lalu nama urut abjad. Symlink dan file sementara upload dilewati.
    pub fn list(&self, rel: &str) -> Result<Vec<FileEntry>, StorageError> {
        let dir = self.resolve(rel)?;
        if !dir.exists() {
            return Err(StorageError::NotFound);
        }
        if !dir.is_dir() {
            return Err(StorageError::NotDirectory);
        }

        let mut out = Vec::new();
        for entry in fs::read_dir(&dir).map_err(io_err)? {
            let entry = entry.map_err(io_err)?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(PART_SUFFIX) {
                continue;
            }
            let meta = entry.metadata().map_err(io_err)?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let is_dir = meta.is_dir();
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0);
            out.push(FileEntry {
                name,
                kind: if is_dir { "dir" } else { "file" },
                size: if is_dir { 0 } else { meta.len() },
                modified_ms,
            });
        }

        out.sort_by(|a, b| {
            (b.kind == "dir")
                .cmp(&(a.kind == "dir"))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(out)
    }

    /// Memeriksa path tujuan untuk operasi tulis: bukan root, nama valid,
    /// dan folder induk harus sudah ada serta berada di dalam root.
    fn checked_write_target(&self, rel: &str) -> Result<PathBuf, StorageError> {
        let target = self.resolve(rel)?;
        if target == self.root {
            return Err(StorageError::InvalidPath);
        }
        let name = target.file_name().ok_or(StorageError::InvalidPath)?;
        check_name(name)?;
        let parent = target.parent().ok_or(StorageError::InvalidPath)?;
        let canon_parent = fs::canonicalize(parent).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => StorageError::NotFound,
            _ => io_err(e),
        })?;
        if !canon_parent.starts_with(&self.root) {
            return Err(StorageError::InvalidPath);
        }
        if !canon_parent.is_dir() {
            return Err(StorageError::NotDirectory);
        }
        Ok(target)
    }

    /// Membuat satu folder baru. Folder induk harus sudah ada.
    pub fn create_dir(&self, rel: &str) -> Result<(), StorageError> {
        let target = self.checked_write_target(rel)?;
        match fs::create_dir(&target) {
            Ok(()) => Ok(()),
            Err(e) => match e.kind() {
                io::ErrorKind::AlreadyExists => Err(StorageError::AlreadyExists),
                io::ErrorKind::NotFound => Err(StorageError::NotFound),
                _ => Err(io_err(e)),
            },
        }
    }

    /// Menyiapkan upload: mengembalikan (path tujuan, path file sementara).
    /// Tujuan yang sudah ada (file, folder, atau symlink) ditolak agar tidak tertimpa.
    pub fn upload_target(&self, rel: &str) -> Result<(PathBuf, PathBuf), StorageError> {
        let target = self.checked_write_target(rel)?;
        if target.symlink_metadata().is_ok() {
            return Err(StorageError::AlreadyExists);
        }
        // Nama unik per upload, supaya dua upload ke tujuan yang sama tidak berbagi file.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let part = target.with_file_name(format!(".upload-{stamp}-{seq}{PART_SUFFIX}"));
        Ok((target, part))
    }

    /// Memindahkan file sementara upload ke tujuan akhir. Pindah dilakukan sebagai satu operasi.
    pub fn commit_upload(&self, part: &Path, target: &Path) -> Result<(), StorageError> {
        let _lock = self.commit_lock.lock().unwrap_or_else(|e| e.into_inner());
        if target.symlink_metadata().is_ok() {
            return Err(StorageError::AlreadyExists);
        }
        fs::rename(part, target).map_err(io_err)
    }

    /// Menghapus satu file, atau satu folder yang kosong. Root dan symlink tidak bisa dihapus.
    pub fn delete(&self, rel: &str) -> Result<(), StorageError> {
        let target = self.resolve(rel)?;
        if target == self.root {
            return Err(StorageError::InvalidPath);
        }
        let meta = target.symlink_metadata().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => StorageError::NotFound,
            _ => io_err(e),
        })?;
        if meta.file_type().is_symlink() {
            return Err(StorageError::InvalidPath);
        }
        if meta.is_dir() {
            let mut entries = fs::read_dir(&target).map_err(io_err)?;
            if entries.next().is_some() {
                return Err(StorageError::NotEmpty);
            }
            fs::remove_dir(&target).map_err(io_err)
        } else {
            fs::remove_file(&target).map_err(io_err)
        }
    }

    /// Mengganti nama atau memindahkan satu file/folder. Tujuan tidak boleh sudah ada.
    /// Memindahkan folder ke dalam dirinya sendiri ditolak.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), StorageError> {
        let src = self.resolve(from)?;
        if src == self.root {
            return Err(StorageError::InvalidPath);
        }
        let src_name = src.file_name().ok_or(StorageError::InvalidPath)?;
        check_name(src_name)?;
        let meta = src.symlink_metadata().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => StorageError::NotFound,
            _ => io_err(e),
        })?;
        if meta.file_type().is_symlink() {
            return Err(StorageError::InvalidPath);
        }
        let dst = self.checked_write_target(to)?;
        if dst.symlink_metadata().is_ok() {
            return Err(StorageError::AlreadyExists);
        }
        if meta.is_dir() && dst.starts_with(&src) {
            return Err(StorageError::InvalidPath);
        }
        fs::rename(&src, &dst).map_err(io_err)
    }

    /// Menyalin satu file. Tujuan tidak boleh sudah ada. Folder tidak bisa disalin.
    pub fn copy_file(&self, from: &str, to: &str) -> Result<(), StorageError> {
        let src = self.file_path(from)?;
        if src.symlink_metadata().map_err(io_err)?.file_type().is_symlink() {
            return Err(StorageError::InvalidPath);
        }
        let (target, part) = self.upload_target(to)?;
        let result = fs::copy(&src, &part)
            .map_err(io_err)
            .and_then(|_| self.commit_upload(&part, &target));
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }

    /// Path absolut sebuah file untuk diunduh. Folder dan path yang tidak ada ditolak.
    pub fn file_path(&self, rel: &str) -> Result<PathBuf, StorageError> {
        let path = self.resolve(rel)?;
        // File sementara upload tidak boleh diunduh, walau path-nya diketahui.
        if let Some(name) = path.file_name() {
            if name.to_string_lossy().ends_with(PART_SUFFIX) {
                return Err(StorageError::NotFound);
            }
        }
        if !path.exists() {
            return Err(StorageError::NotFound);
        }
        if path.is_dir() {
            return Err(StorageError::IsDirectory);
        }
        Ok(path)
    }

    /// Total ukuran semua file di dalam root (symlink tidak dihitung).
    pub fn usage_bytes(&self) -> Result<u64, StorageError> {
        tree_bytes(&self.root)
    }

    /// Mencari nama yang mengandung `query` (tanpa membedakan huruf besar kecil) di bawah `rel`.
    /// Pencarian dibatasi jumlah hasil dan jumlah entri yang dibaca, supaya tetap ringan di HP.
    pub fn search(&self, rel: &str, query: &str, limit: usize) -> Result<Vec<SearchHit>, StorageError> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Err(StorageError::InvalidPath);
        }
        let start = self.resolve(rel)?;
        if !start.exists() {
            return Err(StorageError::NotFound);
        }
        if !start.is_dir() {
            return Err(StorageError::NotDirectory);
        }
        let limit = limit.clamp(1, SEARCH_MAX_HITS);

        let mut hits = Vec::new();
        let mut stack = vec![start];
        let mut visited = 0usize;
        while let Some(dir) = stack.pop() {
            // Folder yang tidak bisa dibaca dilewati, tidak menggagalkan seluruh pencarian.
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries {
                let Ok(entry) = entry else { continue };
                visited += 1;
                if visited > SEARCH_MAX_VISITED || hits.len() >= limit {
                    return Ok(hits);
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(PART_SUFFIX) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                if meta.file_type().is_symlink() {
                    continue;
                }
                let path = entry.path();
                let is_dir = meta.is_dir();
                if is_dir {
                    stack.push(path.clone());
                }
                if name.to_lowercase().contains(&needle) {
                    hits.push(SearchHit {
                        path: rel_string(&self.root, &path),
                        name,
                        kind: if is_dir { "dir" } else { "file" },
                        size: if is_dir { 0 } else { meta.len() },
                    });
                }
            }
        }
        Ok(hits)
    }

    /// Ukuran tiap entri langsung di dalam `rel`, dihitung rekursif untuk folder.
    /// Diurutkan dari yang terbesar. Dibatasi `ANALYTICS_MAX_ENTRIES` entri teratas.
    pub fn analytics(&self, rel: &str) -> Result<Vec<UsageEntry>, StorageError> {
        Ok(self.analytics_report(rel)?.items)
    }

    /// Sama seperti `analytics`, tapi juga mengembalikan total seluruh isi `rel`
    /// (termasuk entri yang terpotong batas) dan penanda apakah daftar terpotong.
    pub fn analytics_report(&self, rel: &str) -> Result<AnalyticsReport, StorageError> {
        let dir = self.resolve(rel)?;
        if !dir.exists() {
            return Err(StorageError::NotFound);
        }
        if !dir.is_dir() {
            return Err(StorageError::NotDirectory);
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&dir).map_err(io_err)? {
            let entry = entry.map_err(io_err)?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(PART_SUFFIX) {
                continue;
            }
            let meta = entry.metadata().map_err(io_err)?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let (kind, bytes) = if meta.is_dir() {
                ("dir", tree_bytes(&entry.path())?)
            } else {
                ("file", meta.len())
            };
            out.push(UsageEntry { name, kind, bytes });
        }
        out.sort_by(|a, b| {
            b.bytes
                .cmp(&a.bytes)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let total_bytes: u64 = out.iter().map(|e| e.bytes).sum();
        let truncated = out.len() > ANALYTICS_MAX_ENTRIES;
        out.truncate(ANALYTICS_MAX_ENTRIES);
        Ok(AnalyticsReport {
            items: out,
            total_bytes,
            truncated,
        })
    }
}

/// Jumlah entri maksimal yang dikembalikan analitik satu folder.
pub const ANALYTICS_MAX_ENTRIES: usize = 500;

/// Hasil analitik satu folder. `total_bytes` mencakup semua entri, termasuk yang terpotong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyticsReport {
    pub items: Vec<UsageEntry>,
    pub total_bytes: u64,
    pub truncated: bool,
}

/// Jumlah entri maksimal yang dibaca satu pencarian.
const SEARCH_MAX_VISITED: usize = 20_000;
/// Jumlah hasil maksimal satu pencarian.
pub const SEARCH_MAX_HITS: usize = 200;

/// Satu hasil pencarian nama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    /// Path relatif dari root, dipisah dengan `/`.
    pub path: String,
    pub name: String,
    pub kind: &'static str,
    pub size: u64,
}

/// Ukuran satu entri untuk analitik storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsageEntry {
    pub name: String,
    pub kind: &'static str,
    pub bytes: u64,
}

/// Path relatif dari root dengan pemisah `/`. Kosong jika `abs` bukan di dalam root.
fn rel_string(root: &Path, abs: &Path) -> String {
    abs.strip_prefix(root)
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// Total ukuran file di bawah `dir`, tanpa mengikuti symlink.
fn tree_bytes(dir: &Path) -> Result<u64, StorageError> {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).map_err(io_err)? {
            let entry = entry.map_err(io_err)?;
            let meta = entry.metadata().map_err(io_err)?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }
    Ok(total)
}
