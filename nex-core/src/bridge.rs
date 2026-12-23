//! Lapisan pemanggilan engine dari luar Rust (JNI memakai ini).
//! Runtime Tokio dimiliki satu kali di sini, dan satu engine dipakai per proses.
//! Lokasi database: dari `init()` (Android), lalu env NEX_DB, lalu `nex.db`.

use std::{
    net::SocketAddr,
    sync::{Mutex, MutexGuard, OnceLock},
};

use serde_json::json;
use tokio::runtime::{Builder, Runtime};

use crate::engine::{ServerEngine, ServerState};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static ENGINE: Mutex<Option<ServerEngine>> = Mutex::new(None);
static DB_PATH: Mutex<Option<String>> = Mutex::new(None);
static STORAGE_ROOT: Mutex<Option<String>> = Mutex::new(None);
static TLS: Mutex<bool> = Mutex::new(false);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        // 2 worker cukup untuk perangkat RAM rendah.
        Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("gagal membuat runtime Tokio")
    })
}

/// Dipanggil dari Android dengan lokasi database yang pasti bisa ditulis.
pub fn init(db_path: &str) {
    *lock(&DB_PATH) = Some(db_path.to_string());
}

/// Dipanggil dari Android dengan folder penyimpanan file NEX VPS.
pub fn init_storage(root: &str) {
    *lock(&STORAGE_ROOT) = Some(root.to_string());
}

/// Dipanggil dari Android sebelum `start` untuk memilih HTTP atau HTTPS.
pub fn set_tls(enabled: bool) {
    *lock(&TLS) = enabled;
}

fn db_path() -> String {
    lock(&DB_PATH)
        .clone()
        .or_else(|| std::env::var("NEX_DB").ok())
        .unwrap_or_else(|| "nex.db".to_string())
}

fn current() -> Option<ServerEngine> {
    lock(&ENGINE).clone()
}

fn replace_engine(engine: ServerEngine) -> ServerEngine {
    *lock(&ENGINE) = Some(engine.clone());
    engine
}

fn new_engine(addr: SocketAddr) -> Result<ServerEngine, String> {
    let engine = ServerEngine::with_db(addr, db_path())
        .map_err(|e| format!("gagal membuka database: {e}"))?
        .with_tls(*lock(&TLS));
    match lock(&STORAGE_ROOT).clone() {
        Some(root) => engine
            .with_storage_root(root)
            .map_err(|e| format!("gagal menyiapkan penyimpanan: {e}")),
        None => Ok(engine),
    }
}

pub fn start(bind: &str) -> Result<(), String> {
    let result = start_inner(bind);
    *lock(&LAST_ERROR) = result.as_ref().err().cloned();
    result
}

fn start_inner(bind: &str) -> Result<(), String> {
    let addr: SocketAddr = bind
        .parse()
        .map_err(|e| format!("alamat tidak valid: {e}"))?;

    runtime().block_on(async {
        let engine = match current() {
            Some(e) if e.addr() == addr && e.tls_enabled() == *lock(&TLS) => e,
            Some(e) => {
                if !matches!(e.state().await, ServerState::Stopped | ServerState::Error) {
                    return Err(format!("server sedang aktif di {}", e.addr()));
                }
                replace_engine(new_engine(addr)?)
            }
            None => replace_engine(new_engine(addr)?),
        };
        engine.start().await.map_err(|e| e.to_string())
    })
}

pub fn stop() -> Result<(), String> {
    runtime().block_on(async {
        match current() {
            Some(e) => e.stop().await.map_err(|e| e.to_string()),
            None => Err("server belum pernah dijalankan".to_string()),
        }
    })
}

/// Status engine dalam bentuk JSON. Jika engine belum terbentuk
/// (misalnya database gagal dibuka), error terakhir tetap ditampilkan.
pub fn status_json() -> String {
    match current() {
        Some(e) => {
            let snap = runtime().block_on(e.snapshot());
            serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string())
        }
        None => json!({
            "state": "STOPPED",
            "addr": null,
            "last_error": lock(&LAST_ERROR).clone()
        })
        .to_string(),
    }
}

pub fn logs_json() -> String {
    match current() {
        Some(e) => serde_json::to_string(&e.logs()).unwrap_or_else(|_| "[]".to_string()),
        None => "[]".to_string(),
    }
}
