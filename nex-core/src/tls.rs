//! Sertifikat HTTPS self-signed untuk server.
//!
//! Sertifikat dibuat sekali di folder `tls/` (di samping database), lalu dipakai ulang
//! pada run berikutnya. Sidik jari SHA-256 disimpan terpisah supaya klien bisa melakukan
//! pinning: klien hanya mempercayai sertifikat yang sidik jarinya sudah dicocokkan.

use std::{fs, io, path::Path};

use sha2::{Digest, Sha256};

pub const CERT_FILE: &str = "cert.pem";
pub const KEY_FILE: &str = "key.pem";
pub const FINGERPRINT_FILE: &str = "fingerprint.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsMaterial {
    pub cert_pem: String,
    pub key_pem: String,
    /// SHA-256 dari DER sertifikat, format `AB:CD:...`.
    pub fingerprint: String,
}

/// Memuat sertifikat dari `dir`, atau membuatnya jika belum ada.
pub fn ensure_material(dir: &Path) -> io::Result<TlsMaterial> {
    let cert_path = dir.join(CERT_FILE);
    let key_path = dir.join(KEY_FILE);
    let fp_path = dir.join(FINGERPRINT_FILE);

    if cert_path.exists() && key_path.exists() && fp_path.exists() {
        return Ok(TlsMaterial {
            cert_pem: fs::read_to_string(&cert_path)?,
            key_pem: fs::read_to_string(&key_path)?,
            fingerprint: fs::read_to_string(&fp_path)?.trim().to_string(),
        });
    }

    fs::create_dir_all(dir)?;
    let names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let certified = rcgen::generate_simple_self_signed(names)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    let cert_pem = certified.cert.pem();
    let key_pem = certified.key_pair.serialize_pem();
    let fingerprint = fingerprint_of_der(certified.cert.der().as_ref());

    fs::write(&cert_path, &cert_pem)?;
    fs::write(&key_path, &key_pem)?;
    fs::write(&fp_path, &fingerprint)?;

    Ok(TlsMaterial {
        cert_pem,
        key_pem,
        fingerprint,
    })
}

/// Sidik jari SHA-256 dari DER sertifikat, ditulis sebagai pasangan hex dipisah `:`.
pub fn fingerprint_of_der(der: &[u8]) -> String {
    Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_once_then_reuses_same_material() {
        let dir = std::env::temp_dir().join(format!("nex-tls-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let first = ensure_material(&dir).unwrap();
        assert!(first.cert_pem.contains("BEGIN CERTIFICATE"));
        assert!(first.key_pem.contains("PRIVATE KEY"));
        // 32 byte = 64 digit hex + 31 pemisah ':'
        assert_eq!(first.fingerprint.len(), 95);

        let second = ensure_material(&dir).unwrap();
        assert_eq!(first, second);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fingerprint_format_is_colon_separated_hex() {
        let fp = fingerprint_of_der(b"nex");
        assert_eq!(fp.split(':').count(), 32);
        assert!(fp.split(':').all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit())));
    }
}
