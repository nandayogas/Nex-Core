//! Deploy situs dari repo GitHub publik (Phase 10).
//!
//! Hanya deploy manual. Arsip ZIP diunduh dari `codeload.github.com` lewat HTTPS, lalu
//! diekstrak ke `sites/<nama>`. Tidak ada perintah shell yang dijalankan dari repo, dan
//! tidak ada token yang disimpan (repo privat belum didukung).
//!
//! File dengan nama yang sama ditimpa oleh deploy berikutnya. File lain di folder situs
//! tidak dihapus, sesuai aturan PRD untuk tidak menghapus data pengguna.

use std::{
    io::{Cursor, Read},
    time::Duration,
};

use zip::ZipArchive;

pub const MAX_ZIP_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 5000;
pub const MAX_TOTAL_BYTES: u64 = 200 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum DeployError {
    Download(String),
    BadZip,
    TooLarge,
    Storage(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct DeployReport {
    pub files: usize,
    pub bytes: u64,
}

/// Tujuan penulisan hasil ekstraksi. `rel` selalu relatif terhadap folder situs dan sudah divalidasi.
pub trait Sink {
    fn dir(&mut self, rel: &str) -> Result<(), DeployError>;
    fn file(&mut self, rel: &str, data: &[u8]) -> Result<(), DeployError>;
}

/// `owner/nama`: hanya huruf, angka, `-`, `_`, dan `.`. Segmen `.` dan `..` ditolak.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    [owner, name].iter().all(|p| {
        !p.is_empty()
            && p.len() <= 100
            && *p != "."
            && *p != ".."
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    })
}

/// Nama branch: huruf, angka, `-`, `_`, `.`, dan `/`. Tanpa `..`, `//`, atau awalan `-`.
pub fn valid_branch(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 100
        && !branch.starts_with(['-', '/'])
        && !branch.ends_with('/')
        && !branch.contains("..")
        && !branch.contains("//")
        && branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
}

/// URL arsip. Host dikunci ke `codeload.github.com` supaya tidak bisa diarahkan ke alamat lain.
pub fn archive_url(repo: &str, branch: &str) -> String {
    format!("https://codeload.github.com/{repo}/zip/refs/heads/{branch}")
}

/// Path di dalam situs untuk satu entri ZIP. GitHub membungkus isi dalam satu folder
/// teratas (`repo-branch/`), dan folder itu dibuang. Entri yang keluar dari situs ditolak.
pub fn entry_target(name: &str) -> Option<String> {
    if name.contains(['\\', '\0']) {
        return None;
    }
    let mut parts = name.split('/').filter(|p| !p.is_empty());
    parts.next()?;
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() || rest.iter().any(|p| *p == "." || *p == "..") {
        return None;
    }
    Some(rest.join("/"))
}

/// Mengekstrak ZIP ke `sink`. Symlink dilewati. Entri yang melewati batas ditolak dengan error.
pub fn extract(bytes: &[u8], sink: &mut dyn Sink) -> Result<DeployReport, DeployError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| DeployError::BadZip)?;
    if archive.len() > MAX_ENTRIES {
        return Err(DeployError::TooLarge);
    }
    let mut files = 0usize;
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| DeployError::BadZip)?;
        // Symlink di ZIP disimpan dengan mode Unix 0o120000. Isinya path tujuan, jadi dilewati.
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            continue;
        }
        let Some(rel) = entry_target(entry.name()) else {
            continue;
        };
        if entry.is_dir() {
            sink.dir(&rel)?;
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_TOTAL_BYTES {
            return Err(DeployError::TooLarge);
        }
        let mut data = Vec::with_capacity(entry.size().min(MAX_TOTAL_BYTES) as usize);
        // Ukuran di header ZIP bisa tidak akurat, jadi pembacaan tetap dibatasi.
        (&mut entry)
            .take(MAX_TOTAL_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|_| DeployError::BadZip)?;
        if data.len() as u64 > MAX_TOTAL_BYTES {
            return Err(DeployError::TooLarge);
        }
        sink.file(&rel, &data)?;
        files += 1;
    }
    Ok(DeployReport {
        files,
        bytes: total,
    })
}

/// Mengunduh arsip branch dari GitHub. Ukuran dibatasi `MAX_ZIP_BYTES`.
pub fn download(repo: &str, branch: &str) -> Result<Vec<u8>, DeployError> {
    let response = ureq::get(&archive_url(repo, branch))
        .timeout(DOWNLOAD_TIMEOUT)
        .call()
        .map_err(|e| DeployError::Download(e.to_string()))?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(MAX_ZIP_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| DeployError::Download(e.to_string()))?;
    if buf.len() as u64 > MAX_ZIP_BYTES {
        return Err(DeployError::TooLarge);
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_and_branch_rules() {
        assert!(valid_repo("nandayogas/Nex-Core"));
        assert!(valid_repo("user.name/site_1"));
        assert!(!valid_repo("nandayogas"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("../etc"));
        assert!(!valid_repo("a/.."));
        assert!(!valid_repo("a/b?x=1"));
        assert!(valid_branch("main"));
        assert!(valid_branch("release/1.2"));
        assert!(!valid_branch("-x"));
        assert!(!valid_branch("a/../b"));
        assert!(!valid_branch("a//b"));
        assert!(!valid_branch("a b"));
    }

    #[test]
    fn archive_url_is_fixed_to_codeload() {
        assert_eq!(
            archive_url("owner/repo", "main"),
            "https://codeload.github.com/owner/repo/zip/refs/heads/main"
        );
    }

    #[test]
    fn entry_target_strips_top_folder_and_blocks_escape() {
        assert_eq!(entry_target("repo-main/index.html").as_deref(), Some("index.html"));
        assert_eq!(entry_target("repo-main/css/a.css").as_deref(), Some("css/a.css"));
        assert_eq!(entry_target("repo-main/"), None);
        assert_eq!(entry_target("repo-main/../x"), None);
        assert_eq!(entry_target("repo-main/a\\b"), None);
    }

    #[derive(Default)]
    struct Collect {
        dirs: Vec<String>,
        files: Vec<(String, Vec<u8>)>,
    }

    impl Sink for Collect {
        fn dir(&mut self, rel: &str) -> Result<(), DeployError> {
            self.dirs.push(rel.to_string());
            Ok(())
        }
        fn file(&mut self, rel: &str, data: &[u8]) -> Result<(), DeployError> {
            self.files.push((rel.to_string(), data.to_vec()));
            Ok(())
        }
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        use zip::{write::FileOptions, ZipWriter};
        let mut out = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut out);
            for (name, data) in entries {
                zw.start_file(*name, FileOptions::<()>::default()).unwrap();
                zw.write_all(data).unwrap();
            }
            zw.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn extract_keeps_inner_tree_and_counts_files() {
        let zip = make_zip(&[
            ("repo-main/index.html", b"<h1>hi</h1>"),
            ("repo-main/css/site.css", b"body{}"),
        ]);
        let mut sink = Collect::default();
        let report = extract(&zip, &mut sink).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(sink.files[0].0, "index.html");
        assert_eq!(sink.files[1].0, "css/site.css");
        assert_eq!(sink.files[1].1, b"body{}");
    }

    #[test]
    fn extract_rejects_garbage() {
        let mut sink = Collect::default();
        assert_eq!(extract(b"bukan zip", &mut sink), Err(DeployError::BadZip));
    }
}
