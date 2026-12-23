use std::{net::SocketAddr, path::{Path, PathBuf}, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::{
    net::TcpListener,
    sync::{broadcast, oneshot, RwLock},
    task::JoinHandle,
};
use tracing::{error, info};

use crate::{
    auth::AuthStore,
    db::LogStore,
    error::CoreError,
    http,
    kv::KvStore,
    logs::{LogBuffer, LogEntry},
    requests::RequestLog,
    services::ServiceStore,
    sites::SiteStore,
    storage::Storage,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ServerState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusView {
    pub state: ServerState,
    pub addr: String,
    pub last_error: Option<String>,
    /// Lama server berjalan sejak Start terakhir; kosong jika tidak RUNNING.
    pub uptime_secs: Option<u64>,
    /// Jumlah IP yang mengirim request dalam 5 menit terakhir; kosong jika tidak RUNNING.
    pub active_clients: Option<usize>,
    /// Kondisi RAM dan CPU nyata dari /proc; kolom kosong jika tidak bisa dibaca.
    pub resources: crate::monitor::Resources,
}

struct Inner {
    state: ServerState,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    last_error: Option<String>,
    started: Option<std::time::Instant>,
}

#[derive(Clone)]
pub struct ServerEngine {
    inner: Arc<RwLock<Inner>>,
    addr: SocketAddr,
    logs: Arc<LogBuffer>,
    auth: Arc<AuthStore>,
    storage: Arc<Storage>,
    sites: Arc<SiteStore>,
    services: Arc<ServiceStore>,
    requests: Arc<RequestLog>,
    shares: Arc<crate::shares::ShareStore>,
    kv: Arc<KvStore>,
    shutdown_tx: broadcast::Sender<()>,
    /// Jika true, server melayani HTTPS dengan sertifikat self-signed. Default: HTTP.
    tls: bool,
    /// Folder tempat sertifikat HTTPS disimpan.
    tls_dir: PathBuf,
}

const LOG_CAPACITY: usize = 500;

impl ServerEngine {
    /// Engine dengan log hanya di memori.
    pub fn new(addr: SocketAddr) -> Self {
        let root = std::env::temp_dir().join("nex-storage-default");
        Self::with_logs(
            addr,
            LogBuffer::new(LOG_CAPACITY),
            AuthStore::in_memory().expect("gagal membuat auth in-memory"),
            Storage::new(root).expect("gagal membuat folder penyimpanan"),
            SiteStore::in_memory().expect("gagal membuat registry situs in-memory"),
            ServiceStore::in_memory().expect("gagal membuat registry layanan in-memory"),
        )
    }

    /// Engine dengan log disimpan ke SQLite di `db_path`.
    /// Riwayat log dari run sebelumnya langsung dimuat.
    pub fn with_db(addr: SocketAddr, db_path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let path = db_path.as_ref();
        let store = Arc::new(LogStore::open(path)?);
        let auth = AuthStore::open(path)?;
        let sites = SiteStore::open(path)?;
        let services = ServiceStore::open(path)?;
        let root = path.parent().unwrap_or(Path::new(".")).join("storage");
        let mut engine = Self::with_logs(
            addr,
            LogBuffer::with_store(LOG_CAPACITY, store),
            auth,
            Storage::new(root)?,
            sites,
            services,
        );
        engine.kv = Arc::new(KvStore::open(path)?);
        engine.tls_dir = path.parent().unwrap_or(Path::new(".")).join("tls");
        Ok(engine)
    }

    /// Mengaktifkan HTTPS. Harus dipanggil sebelum `start`.
    pub fn with_tls(mut self, enabled: bool) -> Self {
        self.tls = enabled;
        self
    }

    pub fn tls_enabled(&self) -> bool {
        self.tls
    }

    /// Mengatur folder root penyimpanan file. Dipanggil sebelum engine dipakai.
    pub fn with_storage_root(mut self, root: impl AsRef<Path>) -> Result<Self, CoreError> {
        self.storage = Arc::new(Storage::new(root)?);
        Ok(self)
    }

    fn with_logs(
        addr: SocketAddr,
        logs: LogBuffer,
        auth: AuthStore,
        storage: Storage,
        sites: SiteStore,
        services: ServiceStore,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                state: ServerState::Stopped,
                shutdown: None,
                task: None,
                last_error: None,
                started: None,
            })),
            addr,
            logs: Arc::new(logs),
            auth: Arc::new(auth),
            storage: Arc::new(storage),
            sites: Arc::new(sites),
            services: Arc::new(services),
            requests: Arc::new(RequestLog::default()),
            shares: Arc::default(),
            kv: Arc::new(KvStore::in_memory().expect("gagal membuat database in-memory")),
            shutdown_tx: broadcast::channel(4).0,
            tls: false,
            tls_dir: std::env::temp_dir().join("nex-tls-default"),
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub async fn state(&self) -> ServerState {
        self.inner.read().await.state
    }

    pub async fn last_error(&self) -> Option<String> {
        self.inner.read().await.last_error.clone()
    }

    pub async fn snapshot(&self) -> StatusView {
        let g = self.inner.read().await;
        StatusView {
            active_clients: match g.state {
                ServerState::Running => Some(self.requests.clients(5 * 60 * 1000).len()),
                _ => None,
            },
            state: g.state,
            addr: self.addr.to_string(),
            last_error: g.last_error.clone(),
            resources: crate::monitor::sample(),
            uptime_secs: match g.state {
                ServerState::Running => g.started.map(|t| t.elapsed().as_secs()),
                _ => None,
            },
        }
    }

    /// Database key-value untuk developer.
    pub fn kv(&self) -> &KvStore {
        &self.kv
    }

    /// Log request HTTP di memori.
    pub fn shares(&self) -> &crate::shares::ShareStore {
        &self.shares
    }

    pub fn requests(&self) -> &RequestLog {
        &self.requests
    }

    /// Penyimpanan file pribadi.
    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    /// Penyimpanan autentikasi admin dan sesi.
    pub fn auth(&self) -> &AuthStore {
        &self.auth
    }

    /// Registry situs statis.
    pub fn sites(&self) -> &SiteStore {
        &self.sites
    }

    /// Registry layanan (App Manager).
    pub fn services(&self) -> &ServiceStore {
        &self.services
    }

    /// Log terbaru dari engine (maksimal 200 entri).
    pub fn logs(&self) -> Vec<LogEntry> {
        self.logs.recent(200)
    }

    /// Sinyal berhenti untuk koneksi yang berumur panjang, misalnya WebSocket.
    pub fn shutdown_signal(&self) -> broadcast::Receiver<()> {
        self.shutdown_tx.subscribe()
    }

    pub async fn start(&self) -> Result<(), CoreError> {
        let mut g = self.inner.write().await;
        if !matches!(g.state, ServerState::Stopped | ServerState::Error) {
            return Err(CoreError::InvalidState(g.state));
        }
        g.state = ServerState::Starting;
        g.last_error = None;

        // Bind dulu: jika gagal, state langsung ERROR, bukan RUNNING palsu.
        let listener = match std::net::TcpListener::bind(self.addr)
            .and_then(|l| l.set_nonblocking(true).map(|_| l))
        {
            Ok(l) => l,
            Err(e) => {
                error!(addr = %self.addr, error = %e, "gagal bind listener");
                self.logs.push("ERROR", format!("gagal bind {}: {}", self.addr, e));
                g.state = ServerState::Error;
                g.last_error = Some(e.to_string());
                return Err(CoreError::Io(e));
            }
        };

        // Muat sertifikat HTTPS sebelum task dijalankan, agar kegagalan langsung terlihat.
        let tls_config = if self.tls {
            match tls_config(&self.tls_dir).await {
                Ok(c) => Some(c),
                Err(e) => {
                    error!(error = %e, "gagal menyiapkan HTTPS");
                    self.logs.push("ERROR", format!("gagal menyiapkan HTTPS: {e}"));
                    g.state = ServerState::Error;
                    g.last_error = Some(e.to_string());
                    return Err(CoreError::Io(e));
                }
            }
        } else {
            None
        };

        let (tx, rx) = oneshot::channel::<()>();
        let inner = self.inner.clone();
        let logs = self.logs.clone();
        let app = http::router(self.clone());

        let task = tokio::spawn(async move {
            let make_service = app.into_make_service_with_connect_info::<SocketAddr>();
            let result: std::io::Result<()> = match tls_config {
                Some(config) => {
                    let handle = axum_server::Handle::new();
                    let stopper = handle.clone();
                    tokio::spawn(async move {
                        let _ = rx.await;
                        stopper.graceful_shutdown(Some(Duration::from_secs(5)));
                    });
                    axum_server::from_tcp_rustls(listener, config)
                        .handle(handle)
                        .serve(make_service)
                        .await
                }
                None => match TcpListener::from_std(listener) {
                    Ok(l) => {
                        axum::serve(l, make_service)
                            .with_graceful_shutdown(async {
                                let _ = rx.await;
                            })
                            .await
                    }
                    Err(e) => Err(e),
                },
            };

            let mut g = inner.write().await;
            g.shutdown = None;
            g.task = None;
            match result {
                Ok(()) => {
                    info!("server berhenti dengan tertib");
                    logs.push("INFO", "server STOPPED");
                    g.state = ServerState::Stopped;
                }
                Err(e) => {
                    error!(error = %e, "server berhenti karena error");
                    logs.push("ERROR", format!("server berhenti karena error: {e}"));
                    g.state = ServerState::Error;
                    g.last_error = Some(e.to_string());
                }
            }
        });

        g.shutdown = Some(tx);
        g.task = Some(task);
        g.state = ServerState::Running;
        g.started = Some(std::time::Instant::now());
        let scheme = if self.tls { "https" } else { "http" };
        self.logs.push("INFO", format!("server RUNNING di {scheme}://{}", self.addr));
        info!(addr = %self.addr, scheme, "server RUNNING");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), CoreError> {
        let mut g = self.inner.write().await;
        if g.state != ServerState::Running {
            return Err(CoreError::InvalidState(g.state));
        }
        g.state = ServerState::Stopping;
        self.logs.push("INFO", "server STOPPING");

        // Beri tahu koneksi WebSocket dulu, lalu hentikan listener HTTP.
        let _ = self.shutdown_tx.send(());
        if let Some(tx) = g.shutdown.take() {
            let _ = tx.send(());
        }
        let task = g.task.take();
        drop(g); // lepas lock sebelum menunggu, agar task bisa mengambil lock

        if let Some(task) = task {
            let _ = task.await;
        }
        Ok(())
    }

    pub async fn restart(&self) -> Result<(), CoreError> {
        if self.state().await == ServerState::Running {
            self.stop().await?;
        }
        self.start().await
    }
}

/// Menyiapkan konfigurasi rustls dari sertifikat di `dir`.
async fn tls_config(dir: &Path) -> std::io::Result<axum_server::tls_rustls::RustlsConfig> {
    // Pilih provider ring secara eksplisit; aman dipanggil berulang.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let material = crate::tls::ensure_material(dir)?;
    axum_server::tls_rustls::RustlsConfig::from_pem(
        material.cert_pem.into_bytes(),
        material.key_pem.into_bytes(),
    )
    .await
}
