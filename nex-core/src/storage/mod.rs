//! Penyimpanan file pribadi. Semua path dibatasi di dalam satu folder root.

use std::{
    fs,
    io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::Serialize;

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
    Io(String),
}

#[derive(Debug)]
pub struct Storage {
    root: PathBuf,
}

fn io_err(e: io::Error) -> StorageError {
    StorageError::Io(e.to_string())
}

impl Storage {
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self {
            root: fs::canonicalize(root)?,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Mengubah path relatif (misalnya "foto/2026") menjadi path absolut di dalam root.
    /// Path yang keluar dari root ("..", path absolut, atau symlink ke luar) ditolak.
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

    /// Isi satu folder. Folder dulu, lalu nama urut abjad. Symlink dilewati.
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
                name: entry.file_name().to_string_lossy().to_string(),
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

    /// Total ukuran semua file di dalam root (symlink tidak dihitung).
    pub fn usage_bytes(&self) -> Result<u64, StorageError> {
        let mut total = 0u64;
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).map_err(io_err)? {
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
}
