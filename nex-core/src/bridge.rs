//! Lapisan pemanggilan engine dari luar Rust (JNI memakai ini).
//! Runtime Tokio dimiliki satu kali di sini, dan satu engine dipakai per proses.
//! Lokasi database diambil dari env NEX_DB (default `nex.db`).

use std::{
    net::SocketAddr,
    sync::{Mutex, OnceLock},
};

use serde_json::json;
use tokio::runtime::{Builder, Runtime};

use crate::engine::{ServerEngine, ServerState};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static ENGINE: Mutex<Option<ServerEngine>> = Mutex::new(None);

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

fn db_path() -> String {
    std::env::var("NEX_DB").unwrap_or_else(|_| "nex.db".to_string())
}

fn current() -> Option<ServerEngine> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn replace_engine(engine: ServerEngine) -> ServerEngine {
    *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = Some(engine.clone());
    engine
}

pub fn start(bind: &str) -> Result<(), String> {
    let addr: SocketAddr = bind
        .parse()
        .map_err(|e| format!("alamat tidak valid: {e}"))?;

    runtime().block_on(async {
        let engine = match current() {
            Some(e) if e.addr() == addr => e,
            Some(e) => {
                if !matches!(e.state().await, ServerState::Stopped | ServerState::Error) {
                    return Err(format!("server sedang aktif di {}", e.addr()));
                }
                replace_engine(ServerEngine::with_db(addr, db_path()).map_err(|e| e.to_string())?)
            }
            None => replace_engine(ServerEngine::with_db(addr, db_path()).map_err(|e| e.to_string())?),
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

/// Status engine dalam bentuk JSON. Jika belum pernah start, state STOPPED.
pub fn status_json() -> String {
    match current() {
        Some(e) => {
            let snap = runtime().block_on(e.snapshot());
            serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string())
        }
        None => json!({"state": "STOPPED", "addr": null, "last_error": null}).to_string(),
    }
}

pub fn logs_json() -> String {
    match current() {
        Some(e) => serde_json::to_string(&e.logs()).unwrap_or_else(|_| "[]".to_string()),
        None => "[]".to_string(),
    }
}
