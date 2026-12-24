//! Penjadwal otomatisasi (Fase 8). Berjalan selama server Running dan berhenti saat server berhenti.
//! Mode `critical` (dari monitor) hanya menjalankan backup. Aksi lain ditunda.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::{sync::broadcast, task::JoinHandle};

use crate::{
    automation::Automation,
    engine::ServerEngine,
    monitor::Mode,
    services::ServiceId,
};

/// Folder backup terjadwal. Ada di dalam folder data, bukan di penyimpanan, supaya tidak ikut terlihat di File Manager.
pub const BACKUP_DIR: &str = "backups";
const TICK: Duration = Duration::from_secs(30);

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Menjalankan penjadwal sampai `shutdown` menerima sinyal.
pub fn spawn(engine: ServerEngine, mut shutdown: broadcast::Receiver<()>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        loop {
            tokio::select! {
                _ = ticker.tick() => run_due(&engine).await,
                _ = shutdown.recv() => break,
            }
        }
    })
}

async fn run_due(engine: &ServerEngine) {
    let critical = matches!(engine.snapshot().await.mode, Mode::Critical);
    let due = match engine.automations().due(now_ms()) {
        Ok(due) => due,
        Err(e) => {
            tracing::warn!(error = %e, "gagal membaca jadwal otomatisasi");
            return;
        }
    };
    for auto in due {
        if critical && auto.action != "backup" {
            // Ditunda: waktu jalan tidak diubah, jadi akan dicoba lagi saat mode normal.
            continue;
        }
        let (ok, message) = run_action(engine, &auto).await;
        if let Err(e) = engine
            .automations()
            .record_run(auto.id, "schedule", ok, &message, now_ms())
        {
            tracing::warn!(error = %e, "gagal mencatat hasil otomatisasi");
        }
    }
}

/// Menjalankan satu aksi. Hasilnya `(berhasil, pesan)`. Tidak pernah panik karena aksi gagal.
pub async fn run_action(engine: &ServerEngine, auto: &Automation) -> (bool, String) {
    match auto.action.as_str() {
        "backup" => backup_action(engine).await,
        "restart_app" => restart_action(engine, &auto.target),
        _ => (false, "aksi tidak dikenal".to_string()),
    }
}

async fn backup_action(engine: &ServerEngine) -> (bool, String) {
    let password = match engine.automations().backup_password() {
        Ok(Some(p)) => p,
        Ok(None) => return (false, "password backup belum diatur".to_string()),
        Err(e) => return (false, format!("gagal membaca password backup: {e}")),
    };
    let Some(data_dir) = engine.data_dir() else {
        return (false, "folder data tidak tersedia".to_string());
    };
    let dest_dir: PathBuf = data_dir.join(BACKUP_DIR);
    if let Err(e) = std::fs::create_dir_all(&dest_dir) {
        return (false, format!("gagal membuat folder backup: {e}"));
    }
    let dest = dest_dir.join(format!("backup-{}.zip", now_ms()));
    let job_dest = dest.clone();
    let result = tokio::task::spawn_blocking(move || {
        crate::backup::export(&data_dir, &job_dest, &password)
    })
    .await;
    match result {
        Ok(Ok(())) => (true, format!("backup tersimpan: {}", dest.display())),
        Ok(Err(e)) => {
            // Berkas setengah jadi dibuang. Ini berkas yang dibuat sistem sendiri, bukan data pengguna.
            let _ = std::fs::remove_file(&dest);
            (false, format!("backup gagal: {e}"))
        }
        Err(e) => (false, format!("backup gagal: {e}")),
    }
}

fn restart_action(engine: &ServerEngine, target: &str) -> (bool, String) {
    let Some(id) = ServiceId::from_key(target) else {
        return (false, "aplikasi tidak dikenal".to_string());
    };
    if !engine.services().is_installed(id) {
        return (false, format!("{} belum dipasang", id.label()));
    }
    let off = engine.services().set_enabled(id, false);
    let on = engine.services().set_enabled(id, true);
    if off.is_err() || on.is_err() {
        return (false, format!("restart {} gagal", id.label()));
    }
    (true, format!("{} direstart ulang", id.label()))
}
