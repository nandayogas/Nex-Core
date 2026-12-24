use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    time::{Duration, Instant},
};

use axum::{
    async_trait,
    body::Body,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, FromRequestParts, Path, Query, Request, State,
    },
    http::{
        header::{
            ACCESS_CONTROL_ALLOW_ORIGIN, AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_LENGTH,
            CONTENT_SECURITY_POLICY, CONTENT_TYPE,
        },
        request::Parts,
        HeaderMap, HeaderValue, Method, StatusCode,
    },
    response::{Html, IntoResponse, Response},
    middleware::{self, Next},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tracing::error;
use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::{
    auth::{AuthError, DeviceStatus, TokenError, SESSION_TTL_SECS},
    engine::{ServerEngine, ServerState, StatusView},
    kv::KvError,
    logs::LogEntry,
    requests::RequestEntry,
    services::{ServiceError, ServiceId},
    storage::{StorageError, MAX_UPLOAD_BYTES},
};

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

#[derive(Deserialize)]
struct Credentials {
    password: String,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

mod hosting;

fn error_response(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

fn auth_error(e: AuthError) -> Response {
    match e {
        AuthError::AlreadySetup => error_response(StatusCode::CONFLICT, "admin sudah disetup"),
        AuthError::NotSetup => error_response(StatusCode::CONFLICT, "admin belum disetup"),
        AuthError::WeakPassword => {
            error_response(StatusCode::BAD_REQUEST, "password minimal 8 karakter")
        }
        AuthError::WrongPassword => error_response(StatusCode::UNAUTHORIZED, "password salah"),
        AuthError::Locked { retry_after_secs } => (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": "terlalu banyak percobaan",
                "retry_after": retry_after_secs
            })),
        )
            .into_response(),
        AuthError::DevicePending => (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "perangkat ini menunggu persetujuan dari HP server",
                "code": "device_pending"
            })),
        )
            .into_response(),
        AuthError::DeviceRevoked => {
            error_response(StatusCode::FORBIDDEN, "akses perangkat ini sudah dicabut")
        }
        AuthError::DeviceInvalid => error_response(
            StatusCode::BAD_REQUEST,
            "header X-Device-Id wajib ada dan formatnya harus benar",
        ),
        AuthError::TooManyDevices => error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "terlalu banyak perangkat tercatat",
        ),
        AuthError::Internal(msg) => {
            // Detail disimpan di log server, tidak dikirim ke klien.
            error!(error = %msg, "kesalahan autentikasi");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(|t| t.trim().to_string())
}

/// Token untuk WebSocket, karena browser tidak bisa mengirim header Authorization di sana.
fn query_token(parts: &Parts) -> Option<String> {
    parts
        .uri
        .query()?
        .split('&')
        .find_map(|kv| kv.strip_prefix("token="))
        .map(|t| t.to_string())
}

/// Extractor: lolos hanya jika membawa sesi admin yang valid lewat header Authorization.
/// Token di query string tidak diterima di sini, supaya tidak tercatat di log atau riwayat.
pub struct Authed;

fn check_session(token: Option<String>, engine: &ServerEngine) -> Result<(), Response> {
    match token {
        Some(t) if engine.auth().validate(&t) => Ok(()),
        _ => Err(error_response(
            StatusCode::UNAUTHORIZED,
            "sesi tidak valid atau sudah habis",
        )),
    }
}

#[async_trait]
impl FromRequestParts<ServerEngine> for Authed {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        engine: &ServerEngine,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers);
        // API token hanya boleh membaca (GET).
        if parts.method == Method::GET {
            if token.as_deref().is_some_and(|t| engine.auth().validate_api_token(t)) {
                return Ok(Authed);
            }
        }
        check_session(token, engine).map(|()| Authed)
    }
}

/// Extractor khusus WebSocket. Browser tidak bisa mengirim header Authorization
/// pada handshake WebSocket, jadi token boleh lewat `?token=` di rute ini saja.
pub struct AuthedWs;

#[async_trait]
impl FromRequestParts<ServerEngine> for AuthedWs {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        engine: &ServerEngine,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).or_else(|| query_token(parts));
        check_session(token, engine).map(|()| AuthedWs)
    }
}

async fn auth_state(State(engine): State<ServerEngine>) -> Response {
    match engine.auth().is_setup() {
        Ok(setup) => Json(json!({ "setup": setup })).into_response(),
        Err(e) => auth_error(e),
    }
}

/// `true` jika permintaan berasal dari HP yang menjalankan server:
/// lewat loopback, atau lewat IP yang sama dengan alamat bind (mode LAN).
fn is_same_device(peer: IpAddr, bind: IpAddr) -> bool {
    peer.is_loopback() || peer == bind
}

async fn auth_setup(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(engine): State<ServerEngine>,
    Json(body): Json<Credentials>,
) -> Response {
    // Cegah perangkat lain di Wi-Fi membuat password admin lebih dulu.
    if !is_same_device(peer.ip(), engine.addr().ip()) {
        return error_response(
            StatusCode::FORBIDDEN,
            "password admin hanya bisa dibuat dari HP yang menjalankan server",
        );
    }
    match engine.auth().setup(&body.password) {
        Ok(()) => (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response(),
        Err(e) => auth_error(e),
    }
}

/// Header dari klien. `X-Device-Id` wajib untuk login dari perangkat lain, `X-Device-Name` opsional.
fn device_headers(headers: &HeaderMap) -> Option<(String, String)> {
    let key = headers.get("x-device-id")?.to_str().ok()?.trim().to_string();
    let name = headers
        .get("x-device-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    Some((key, name))
}

async fn auth_login(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(engine): State<ServerEngine>,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> Response {
    let client = peer.ip().to_string();
    let result = if is_same_device(peer.ip(), engine.addr().ip()) {
        // HP server sendiri tidak perlu disetujui.
        engine.auth().login_from(&body.password, &client)
    } else {
        match device_headers(&headers) {
            Some((key, name)) => engine.auth().login_device(&body.password, &client, &key, &name),
            None => Err(AuthError::DeviceInvalid),
        }
    };
    match result {
        Ok(token) => Json(json!({
            "token": token,
            "expires_in": SESSION_TTL_SECS
        }))
        .into_response(),
        Err(e) => auth_error(e),
    }
}

async fn auth_logout(State(engine): State<ServerEngine>, headers: HeaderMap) -> Response {
    if let Some(token) = bearer_token(&headers) {
        if let Err(e) = engine.auth().logout(&token) {
            return auth_error(e);
        }
    }
    Json(json!({ "ok": true })).into_response()
}

/// Halaman dashboard. Isinya tidak memuat data server; data diambil lewat API setelah login.
const DASHBOARD_HTML: &str = include_str!("../../web/index.html");

async fn dashboard() -> Html<&'static str> {
    Html(DASHBOARD_HTML)
}

/// Status diambil langsung dari engine, bukan nilai tiruan.
async fn status(_auth: Authed, State(engine): State<ServerEngine>) -> Json<StatusView> {
    Json(engine.snapshot().await)
}

/// Isi dashboard: kondisi sekarang plus riwayat metrik terbaru.
#[derive(Serialize)]
struct DashboardMetrics {
    current: StatusView,
    history: Vec<crate::engine::HistoryPoint>,
}

/// `GET /api/dashboard/metrics`: kondisi sekarang dan riwayat, dari data nyata engine.
async fn dashboard_metrics(
    _auth: Authed,
    State(engine): State<ServerEngine>,
) -> Json<DashboardMetrics> {
    let current = engine.snapshot().await;
    Json(DashboardMetrics {
        current,
        history: engine.history(),
    })
}

/// Log server nyata dari buffer engine, urut dari lama ke baru.
async fn logs(_auth: Authed, State(engine): State<ServerEngine>) -> Json<Vec<LogEntry>> {
    Json(engine.logs())
}

/// Upgrade ke WebSocket. Setelah terhubung, server mengirim snapshot tiap 2 detik.
async fn ws_handler(
    _auth: AuthedWs,
    ws: WebSocketUpgrade,
    State(engine): State<ServerEngine>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| ws_session(socket, engine))
}

async fn ws_session(mut socket: WebSocket, engine: ServerEngine) {
    let mut ticker = tokio::time::interval(Duration::from_secs(2));
    let mut shutdown = engine.shutdown_signal();

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let payload = json!({
                    "type": "snapshot",
                    "status": engine.snapshot().await,
                    "logs": engine.logs(),
                });
                if socket.send(Message::Text(payload.to_string())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                    _ => {}
                }
            }
            _ = shutdown.recv() => {
                // Server sedang berhenti: tutup koneksi agar shutdown tidak menunggu selamanya.
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
        }
    }
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    path: String,
}

fn storage_error(e: StorageError) -> Response {
    match e {
        StorageError::InvalidPath => error_response(StatusCode::BAD_REQUEST, "path tidak valid"),
        StorageError::NotFound => error_response(StatusCode::NOT_FOUND, "folder tidak ditemukan"),
        StorageError::NotDirectory => error_response(StatusCode::BAD_REQUEST, "bukan folder"),
        StorageError::IsDirectory => error_response(StatusCode::BAD_REQUEST, "bukan file"),
        StorageError::AlreadyExists => error_response(StatusCode::CONFLICT, "sudah ada"),
        StorageError::NotEmpty => error_response(StatusCode::CONFLICT, "folder tidak kosong"),
        StorageError::TooLarge => error_response(StatusCode::PAYLOAD_TOO_LARGE, "file terlalu besar"),
        StorageError::Aborted => error_response(StatusCode::BAD_REQUEST, "upload terputus"),
        StorageError::Io(msg) => {
            error!(error = %msg, "kesalahan penyimpanan");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan penyimpanan")
        }
    }
}

/// Isi satu folder di penyimpanan NEX VPS. `?path=foto/2026` (kosong = root).
async fn files_list(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
) -> Response {
    match engine.storage().list(&q.path) {
        Ok(items) => Json(json!({ "path": q.path, "items": items })).into_response(),
        Err(e) => storage_error(e),
    }
}

async fn storage_usage(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.storage().usage_bytes() {
        Ok(used) => Json(json!({ "used_bytes": used })).into_response(),
        Err(e) => storage_error(e),
    }
}

fn ascii_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii() && c != '"' && !c.is_control() { c } else { '_' })
        .collect()
}

/// Menghapus file sementara saat keluar dari scope, termasuk jika request dibatalkan.
/// Setelah upload sukses file sudah dipindah, jadi penghapusan tidak berefek.
struct PartGuard(PathBuf);

impl Drop for PartGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Upload satu file: body mentah (bukan multipart), path tujuan lewat `?path=`.
/// Data ditulis ke file sementara dulu, dan baru dipindah ke tujuan jika sudah lengkap.
async fn files_upload(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    // Phase 8: saat RAM kritis, unggahan baru ditolak supaya server tetap responsif.
    if crate::monitor::ram_critical() {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "RAM perangkat hampir habis, unggahan ditunda",
        );
    }

    let (target, part) = match engine.storage().upload_target(&q.path) {
        Ok(paths) => paths,
        Err(e) => return storage_error(e),
    };

    // Tolak lebih awal jika klien sudah menyatakan ukuran yang terlalu besar.
    let declared = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > MAX_UPLOAD_BYTES) {
        return storage_error(StorageError::TooLarge);
    }

    let _guard = PartGuard(part.clone());
    let mut file = match tokio::fs::File::create(&part).await {
        Ok(f) => f,
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };

    let mut stream = Box::pin(body.into_data_stream());
    let mut written: u64 = 0;
    let outcome: Result<(), StorageError> = loop {
        match stream.next().await {
            None => break Ok(()),
            Some(Err(e)) => {
                error!(error = %e, "upload terputus");
                break Err(StorageError::Aborted);
            }
            Some(Ok(chunk)) => {
                written += chunk.len() as u64;
                if written > MAX_UPLOAD_BYTES {
                    break Err(StorageError::TooLarge);
                }
                if let Err(e) = file.write_all(&chunk).await {
                    break Err(StorageError::Io(e.to_string()));
                }
            }
        }
    };

    let outcome = match outcome {
        Ok(()) => file.flush().await.map_err(|e| StorageError::Io(e.to_string())),
        Err(e) => Err(e),
    };
    drop(file);

    match outcome.and_then(|()| engine.storage().commit_upload(&part, &target)) {
        Ok(()) => (
            StatusCode::CREATED,
            Json(json!({ "path": q.path, "size": written })),
        )
            .into_response(),
        Err(e) => storage_error(e),
    }
}

/// Unduh satu file. Dikirim sebagai aliran, jadi file besar tidak dimuat penuh ke memori.
async fn files_download(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
) -> Response {
    let path = match engine.storage().file_path(&q.path) {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };
    send_file(path).await
}

#[derive(Deserialize)]
struct ShareRevoke {
    id: u64,
}

/// Endpoint kustom: nilai JSON dari koleksi `endpoints`, dipilih lewat nama.
async fn custom_endpoint(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    match engine.kv().items("endpoints") {
        Ok(items) => match items.into_iter().find(|i| i.key == name) {
            Some(item) => Json(item.value).into_response(),
            None => error_response(StatusCode::NOT_FOUND, "endpoint tidak ditemukan"),
        },
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "database gagal dibaca"),
    }
}

async fn shares_create(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
) -> Response {
    if let Err(e) = engine.storage().file_path(&q.path) {
        return storage_error(e);
    }
    match engine.shares().create(&q.path, crate::shares::SHARE_TTL) {
        Some(token) => Json(json!({
            "url_path": format!("/s/{token}"),
            "expires_in_secs": crate::shares::SHARE_TTL.as_secs(),
        }))
        .into_response(),
        None => error_response(StatusCode::CONFLICT, "link aktif sudah penuh, cabut yang lama"),
    }
}

async fn shares_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    Json(json!({ "shares": engine.shares().list() })).into_response()
}

async fn shares_revoke(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ShareRevoke>,
) -> Response {
    if engine.shares().revoke(q.id) {
        Json(json!({ "revoked": q.id })).into_response()
    } else {
        error_response(StatusCode::NOT_FOUND, "link tidak ditemukan")
    }
}

/// Unduhan publik lewat link sementara; tanpa login, hanya satu file.
async fn share_download(
    State(engine): State<ServerEngine>,
    axum::extract::Path(token): axum::extract::Path<String>,
) -> Response {
    if !engine.services().is_enabled(ServiceId::FileServer) {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "file server sedang nonaktif");
    }
    let Some(rel) = engine.shares().path_for(&token) else {
        return error_response(StatusCode::NOT_FOUND, "link tidak berlaku");
    };
    match engine.storage().file_path(&rel) {
        Ok(path) => send_file(path).await,
        Err(e) => storage_error(e),
    }
}

async fn send_file(path: std::path::PathBuf) -> Response {
    let file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };
    let len = match file.metadata().await {
        Ok(m) => m.len(),
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut response = Response::new(Body::from_stream(ReaderStream::new(file)));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    headers.insert(CONTENT_LENGTH, HeaderValue::from(len));
    if let Ok(v) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}\"",
        ascii_filename(&name)
    )) {
        headers.insert(CONTENT_DISPOSITION, v);
    }
    response
}

/// Buat satu folder baru lewat `?path=`. Folder induk harus sudah ada.
async fn files_mkdir(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
) -> Response {
    match engine.storage().create_dir(&q.path) {
        Ok(()) => (StatusCode::CREATED, Json(json!({ "path": q.path }))).into_response(),
        Err(e) => storage_error(e),
    }
}

#[derive(Deserialize)]
struct RenameQuery {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
}

/// Menghapus satu file, atau satu folder kosong, lewat `?path=`.
async fn files_delete(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<ListQuery>,
) -> Response {
    match engine.storage().delete(&q.path) {
        Ok(()) => Json(json!({ "path": q.path, "deleted": true })).into_response(),
        Err(e) => storage_error(e),
    }
}

/// Mengganti nama atau memindahkan file/folder: `?from=lama&to=baru`.
async fn files_rename(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<RenameQuery>,
) -> Response {
    match engine.storage().rename(&q.from, &q.to) {
        Ok(()) => Json(json!({ "from": q.from, "to": q.to })).into_response(),
        Err(e) => storage_error(e),
    }
}

/// Menyalin satu file: `?from=asal&to=tujuan`. Dijalankan di thread blocking.
async fn files_copy(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<RenameQuery>,
) -> Response {
    let RenameQuery { from, to } = q;
    let (src, dst) = (from.clone(), to.clone());
    match tokio::task::spawn_blocking(move || engine.storage().copy_file(&src, &dst)).await {
        Ok(Ok(())) => (StatusCode::CREATED, Json(json!({ "from": from, "to": to }))).into_response(),
        Ok(Err(e)) => storage_error(e),
        Err(e) => storage_error(StorageError::Io(e.to_string())),
    }
}

// ---- Situs statis (Phase 5) ----

fn not_found() -> Response {
    error_response(StatusCode::NOT_FOUND, "tidak ditemukan")
}

fn site_error(e: crate::sites::SiteError) -> Response {
    use crate::sites::SiteError;
    match e {
        SiteError::InvalidName => error_response(
            StatusCode::BAD_REQUEST,
            "nama situs tidak valid (huruf, angka, - dan _, maksimal 64 karakter)",
        ),
        SiteError::Exists => error_response(StatusCode::CONFLICT, "situs sudah ada"),
        SiteError::NotFound => error_response(StatusCode::NOT_FOUND, "situs tidak ditemukan"),
        SiteError::Internal(msg) => {
            error!(error = %msg, "kesalahan registry situs");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

/// Melayani file situs: `/sites/<nama>/<path>`. Tanpa login, hanya untuk situs yang aktif.
/// Path `sites/<nama>/` otomatis memakai `index.html`.
async fn site_serve(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(engine): State<ServerEngine>,
    Path(rest): Path<String>,
) -> Response {
    let (name, rel) = match rest.split_once('/') {
        Some((n, r)) => (n, r),
        None => (rest.as_str(), ""),
    };
    let response = serve_site_file(&engine, name, rel).await;
    // Hanya nama situs yang valid yang dicatat, supaya log tidak penuh sampah.
    if crate::sites::valid_name(name) {
        let _ = engine.sites().record_access(
            name,
            &format!("/sites/{rest}"),
            response.status().as_u16(),
            &peer.ip().to_string(),
        );
    }
    response
}

async fn serve_site_file(engine: &ServerEngine, name: &str, rel: &str) -> Response {
    if !crate::sites::valid_name(name) {
        return not_found();
    }
    match engine.sites().is_active(name) {
        Ok(true) => {}
        _ => return not_found(),
    }
    let rel = if rel.is_empty() || rel.ends_with('/') {
        format!("{rel}index.html")
    } else {
        rel.to_string()
    };
    // Path dicek oleh storage: `..` dan path di luar folder situs ditolak.
    let path = match engine.storage().file_path(&format!("sites/{name}/{rel}")) {
        Ok(p) => p,
        Err(_) => return not_found(),
    };
    let file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return not_found(),
    };
    let len = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => return not_found(),
    };

    let mut response = Response::new(Body::from_stream(ReaderStream::new(file)));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(crate::sites::mime_for(&path)),
    );
    headers.insert(CONTENT_LENGTH, HeaderValue::from(len));
    // Sandbox tanpa `allow-same-origin`: script situs tidak bisa membaca
    // penyimpanan browser milik dashboard walau host dan port-nya sama.
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox allow-scripts allow-forms allow-popups allow-modals"),
    );
    // Halaman ber-sandbox memuat module, font, dan fetch sebagai origin "null".
    // File situs memang publik; rute /api tidak diberi header ini.
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    response
}

#[derive(Deserialize)]
struct AccessQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

/// Log akses situs, terbaru dulu. `?name=` untuk satu situs, `?limit=` 1 sampai 500 (default 100).
async fn sites_logs(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<AccessQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(100).clamp(1, 500) as i64;
    match engine.sites().access_logs(q.name.as_deref(), limit) {
        Ok(logs) => Json(json!({ "logs": logs })).into_response(),
        Err(e) => site_error(e),
    }
}

async fn sites_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.sites().list() {
        Ok(sites) => Json(json!({ "sites": sites })).into_response(),
        Err(e) => site_error(e),
    }
}

#[derive(Deserialize)]
struct SiteName {
    name: String,
}

#[derive(Deserialize)]
struct SiteToggle {
    name: String,
    active: bool,
}

/// Mendaftarkan situs baru dan membuat folder `sites/<nama>` di penyimpanan.
async fn sites_create(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteName>,
) -> Response {
    if let Err(e) = engine.sites().create(&body.name) {
        return site_error(e);
    }
    // Folder induk `sites` dibuat jika belum ada. Error "sudah ada" diabaikan.
    let _ = engine.storage().create_dir("sites");
    if let Err(e) = engine.storage().create_dir(&format!("sites/{}", body.name)) {
        // Folder gagal dibuat: batalkan pendaftaran supaya registry tidak menggantung.
        let _ = engine.sites().delete(&body.name);
        return storage_error(e);
    }
    (StatusCode::CREATED, Json(json!({ "name": body.name }))).into_response()
}

#[derive(Deserialize)]
struct SiteHost {
    name: String,
    hostname: String,
}

async fn sites_host(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteHost>,
) -> Response {
    match engine.sites().set_host(&body.name, &body.hostname) {
        Ok(()) => Json(json!({ "name": body.name, "hostname": body.hostname })).into_response(),
        Err(e) => site_error(e),
    }
}

/// Menyajikan situs di `/` jika header `Host` cocok dengan hostname situs.
/// Path `/api/` dan `/sites/` tidak terpengaruh.
async fn host_router(State(engine): State<ServerEngine>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let host = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|h| h.split(':').next().unwrap_or("").to_ascii_lowercase())
        .unwrap_or_default();
    if host.is_empty() || path.starts_with("/api/") || path.starts_with("/sites/") || path.starts_with("/s/") {
        return next.run(req).await;
    }
    // Rute reverse proxy dicek lebih dulu. Prefix terpanjang yang cocok menang.
    if let Some(route) = hosting::matching_route(&engine, &host, &path) {
        return hosting::proxy_request(engine, route, req).await;
    }
    let Ok(Some(site)) = engine.sites().site_for_host(&host) else {
        return next.run(req).await;
    };
    if !engine.services().is_enabled(ServiceId::WebsiteHosting) {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "hosting situs sedang nonaktif");
    }
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string());
    let response = serve_site_file(&engine, &site, path.trim_start_matches('/')).await;
    let _ = engine.sites().record_access(
        &site,
        &path,
        response.status().as_u16(),
        &peer.unwrap_or_default(),
    );
    response
}

async fn sites_toggle(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteToggle>,
) -> Response {
    match engine.sites().set_active(&body.name, body.active) {
        Ok(()) => Json(json!({ "name": body.name, "active": body.active })).into_response(),
        Err(e) => site_error(e),
    }
}

/// Menghapus situs dari registry. File di `sites/<nama>` tidak ikut dihapus.
async fn sites_delete(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteName>,
) -> Response {
    match engine.sites().delete(&body.name) {
        Ok(()) => Json(json!({ "name": body.name, "deleted": true })).into_response(),
        Err(e) => site_error(e),
    }
}

// ---- Manajemen layanan (Phase 4) ----

/// Rute yang tetap bisa dipakai walau API Server dimatikan:
/// health, login, dan daftar layanan itu sendiri (supaya bisa dinyalakan lagi).
fn api_exempt(path: &str) -> bool {
    path == "/api/health"
        || path.starts_with("/api/auth/")
        || path.starts_with("/api/services")
        || path.starts_with("/api/apps")
}

/// Menolak permintaan ke layanan yang sedang dimatikan, sebelum handler dijalankan.
/// Penentuan layanan hanya dari path. Halaman dashboard `/` tidak dijaga.
async fn service_gate(State(engine): State<ServerEngine>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let required: Vec<ServiceId> = if path.starts_with("/sites/") {
        vec![ServiceId::WebsiteHosting]
    } else if path.starts_with("/api/") && !api_exempt(&path) {
        if path.starts_with("/api/files") || path.starts_with("/api/storage") {
            vec![ServiceId::ApiServer, ServiceId::FileServer]
        } else if path.starts_with("/api/media/") {
            vec![ServiceId::ApiServer, ServiceId::MediaServer]
        } else {
            vec![ServiceId::ApiServer]
        }
    } else {
        Vec::new()
    };

    for id in required {
        if !engine.services().is_enabled(id) {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                &format!("layanan {} sedang nonaktif", id.label()),
            );
        }
    }
    next.run(req).await
}

#[derive(Serialize)]
struct ServiceView {
    id: &'static str,
    label: &'static str,
    enabled: bool,
    running: bool,
    toggleable: bool,
    detail: String,
}

/// Daftar layanan. `running` berarti engine sedang RUNNING dan layanan itu aktif.
async fn services_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let server_up = engine.state().await == ServerState::Running;
    let port = engine.addr().port();
    let items: Vec<ServiceView> = engine
        .services()
        .list()
        .into_iter()
        .map(|(id, enabled)| ServiceView {
            id: id.key(),
            label: id.label(),
            enabled,
            running: server_up && enabled,
            toggleable: id.toggleable(),
            detail: id.detail(port),
        })
        .collect();
    Json(json!({ "services": items })).into_response()
}

// ---------- Fase 7: app center ----------

#[derive(Deserialize)]
struct AppBody {
    id: String,
}

/// Status dari pemeriksaan nyata. Flag hanya dipakai untuk membedakan "stopped" dan "uninstalled".
fn app_status(engine: &ServerEngine, id: ServiceId, server_up: bool, listener_up: bool) -> &'static str {
    if !engine.services().is_installed(id) {
        return "uninstalled";
    }
    if !engine.services().is_enabled(id) {
        return "stopped";
    }
    let ok = match id {
        ServiceId::WebServer => server_up && listener_up,
        ServiceId::Database => engine.kv().collections().is_ok(),
        ServiceId::ApiServer | ServiceId::WebsiteHosting => server_up && listener_up,
        ServiceId::FileServer => listener_up && engine.storage().root().is_dir(),
        ServiceId::MediaServer => listener_up && engine.media().list("", "").is_ok(),
    };
    if ok {
        "running"
    } else {
        "down"
    }
}

fn app_json(
    engine: &ServerEngine,
    id: ServiceId,
    server_up: bool,
    listener_up: bool,
) -> serde_json::Value {
    json!({
        "id": id.key(),
        "label": id.label(),
        "toggleable": id.toggleable(),
        "installed": engine.services().is_installed(id),
        "enabled": engine.services().is_enabled(id),
        "status": app_status(engine, id, server_up, listener_up),
        "version": env!("CARGO_PKG_VERSION"),
        "detail": id.detail(engine.addr().port()),
    })
}

async fn app_probe(engine: &ServerEngine) -> (bool, bool) {
    let server_up = engine.state().await == ServerState::Running;
    let listener_up = server_up && listener_reachable(engine.addr()).await;
    (server_up, listener_up)
}

async fn app_reply(engine: &ServerEngine, id: ServiceId) -> Response {
    let (server_up, listener_up) = app_probe(engine).await;
    Json(app_json(engine, id, server_up, listener_up)).into_response()
}

fn app_store_error(e: ServiceError) -> Response {
    match e {
        ServiceError::NotToggleable => {
            error_response(StatusCode::BAD_REQUEST, "aplikasi inti tidak bisa diubah")
        }
        ServiceError::Internal(msg) => {
            error!(error = %msg, "kesalahan penyimpanan aplikasi");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

fn app_id(body: &AppBody) -> Result<ServiceId, Response> {
    ServiceId::from_key(&body.id)
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "aplikasi tidak ditemukan"))
}

/// Daftar aplikasi dengan status hasil pemeriksaan nyata.
async fn apps_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let (server_up, listener_up) = app_probe(&engine).await;
    let apps: Vec<serde_json::Value> = ServiceId::ALL
        .into_iter()
        .map(|id| app_json(&engine, id, server_up, listener_up))
        .collect();
    Json(json!({ "apps": apps })).into_response()
}

/// Memasang aplikasi bawaan lalu menyalakannya. Data pengguna tidak disentuh.
async fn apps_install(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    if let Err(e) = engine.services().set_installed(id, true) {
        return app_store_error(e);
    }
    if let Err(e) = engine.services().set_enabled(id, true) {
        return app_store_error(e);
    }
    app_reply(&engine, id).await
}

/// Melepas aplikasi dari daftar aktif. Data di penyimpanan tidak dihapus.
async fn apps_uninstall(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    if !id.toggleable() {
        return error_response(StatusCode::BAD_REQUEST, "aplikasi inti tidak bisa dilepas");
    }
    if let Err(e) = engine.services().set_enabled(id, false) {
        return app_store_error(e);
    }
    if let Err(e) = engine.services().set_installed(id, false) {
        return app_store_error(e);
    }
    app_reply(&engine, id).await
}

async fn apps_start(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    if !id.toggleable() {
        return error_response(StatusCode::BAD_REQUEST, "aplikasi inti selalu aktif");
    }
    if !engine.services().is_installed(id) {
        return error_response(StatusCode::CONFLICT, "pasang aplikasi dulu sebelum dijalankan");
    }
    if let Err(e) = engine.services().set_enabled(id, true) {
        return app_store_error(e);
    }
    app_reply(&engine, id).await
}

async fn apps_stop(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    if !id.toggleable() {
        return error_response(StatusCode::BAD_REQUEST, "aplikasi inti selalu aktif");
    }
    if let Err(e) = engine.services().set_enabled(id, false) {
        return app_store_error(e);
    }
    app_reply(&engine, id).await
}

/// Mematikan lalu menyalakan lagi. Untuk aplikasi bawaan, ini menerapkan ulang gerbang layanan.
async fn apps_restart(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    if !id.toggleable() {
        return error_response(StatusCode::BAD_REQUEST, "aplikasi inti selalu aktif");
    }
    if !engine.services().is_installed(id) {
        return error_response(StatusCode::CONFLICT, "pasang aplikasi dulu sebelum dijalankan");
    }
    if let Err(e) = engine.services().set_enabled(id, false) {
        return app_store_error(e);
    }
    if let Err(e) = engine.services().set_enabled(id, true) {
        return app_store_error(e);
    }
    app_reply(&engine, id).await
}

/// Aplikasi bawaan hanya berubah lewat rilis APK, jadi tidak ada versi lain untuk diunduh.
async fn apps_update(
    _auth: Authed,
    State(_engine): State<ServerEngine>,
    Json(body): Json<AppBody>,
) -> Response {
    let id = match app_id(&body) {
        Ok(id) => id,
        Err(res) => return res,
    };
    Json(json!({
        "id": id.key(),
        "updated": false,
        "version": env!("CARGO_PKG_VERSION"),
        "message": "sudah versi terbaru. Modul bawaan hanya berubah lewat rilis APK.",
    }))
    .into_response()
}

#[derive(Deserialize)]
struct ServiceToggle {
    id: String,
    enabled: bool,
}

/// Menyalakan atau mematikan layanan. Web Server dan Database tidak bisa diubah.
async fn services_toggle(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<ServiceToggle>,
) -> Response {
    let Some(id) = ServiceId::from_key(&body.id) else {
        return error_response(StatusCode::NOT_FOUND, "layanan tidak ditemukan");
    };
    match engine.services().set_enabled(id, body.enabled) {
        Ok(()) => Json(json!({ "id": id.key(), "enabled": body.enabled })).into_response(),
        Err(ServiceError::NotToggleable) => {
            error_response(StatusCode::BAD_REQUEST, "layanan ini tidak bisa dimatikan")
        }
        Err(ServiceError::Internal(msg)) => {
            error!(error = %msg, "kesalahan penyimpanan layanan");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

// ---------- Fase 6: log request, API token, dokumentasi ----------

/// Hanya sesi login admin. API token tidak diterima di sini.
pub struct SessionOnly;

#[async_trait]
impl FromRequestParts<ServerEngine> for SessionOnly {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        engine: &ServerEngine,
    ) -> Result<Self, Self::Rejection> {
        check_session(bearer_token(&parts.headers), engine).map(|()| SessionOnly)
    }
}

async fn record_requests(State(engine): State<ServerEngine>, req: Request, next: Next) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let client = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_default();
    let start = Instant::now();
    let res = next.run(req).await;
    if path != "/api/requests" {
        let ms = start.elapsed().as_millis() as u64;
        engine
            .requests()
            .push(&client, &method, &path, res.status().as_u16(), ms);
        if !client.is_empty() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            // Gagal mencatat riwayat tidak boleh menggagalkan request.
            let _ = engine.connections().record(&client, now);
        }
    }
    res
}

async fn requests_list(_auth: Authed, State(engine): State<ServerEngine>) -> Json<Vec<RequestEntry>> {
    Json(engine.requests().recent())
}

async fn api_docs(_auth: Authed) -> Json<serde_json::Value> {
    let item = |method: &str, path: &str, auth: &str, info: &str| {
        json!({ "method": method, "path": path, "auth": auth, "info": info })
    };
    Json(json!({
        "auth": {
            "session": "Authorization: Bearer <token dari /api/auth/login>",
            "api_token": "Authorization: Bearer nex_... (hanya GET)"
        },
        "endpoints": [
            item("GET", "/api/health", "publik", "status hidup dan versi"),
            item("POST", "/api/auth/login", "publik", "body {\"password\":\"...\"}"),
            item("GET", "/api/status", "baca", "state engine"),
            item("GET", "/api/dashboard/metrics", "baca", "kondisi dan riwayat metrik"),
            item("GET", "/api/dashboard/health", "baca", "status per layanan: ok, down, atau stopped"),
            item("GET", "/api/logs", "baca", "log server"),
            item("GET", "/api/requests", "baca", "200 request terakhir"),
            item("GET", "/api/storage", "baca", "pemakaian penyimpanan"),
            item("GET", "/api/files?path=", "baca", "isi folder"),
            item("GET", "/api/files/download?path=", "baca", "unduh file"),
            item("POST", "/api/files/upload?path=", "sesi", "body mentah"),
            item("POST", "/api/files/mkdir?path=", "sesi", "buat folder"),
            item("POST", "/api/files/delete?path=", "sesi", "hapus"),
            item("POST", "/api/files/rename?from=&to=", "sesi", "ganti nama"),
            item("POST", "/api/files/copy?from=&to=", "sesi", "salin file"),
            item("GET", "/api/sites", "baca", "daftar situs"),
            item("GET", "/api/sites/domains?name=", "baca", "daftar domain situs"),
            item("POST", "/api/sites/domains/add", "sesi", "body {\"name\",\"hostname\"}"),
            item("POST", "/api/sites/domains/remove", "sesi", "body {\"name\",\"hostname\"}"),
            item("POST", "/api/sites/deploy", "sesi", "body {\"name\",\"repo\",\"branch\"}, deploy manual dari GitHub"),
            item("GET", "/api/proxy", "baca", "daftar rute reverse proxy"),
            item("GET", "/api/hosting/status", "baca", "status listener, situs, hostname, dan konfigurasi publik"),
            item("GET", "/api/hosting/health", "baca", "status layanan hosting dan jumlah situs tanpa domain"),
            item("POST", "/api/hosting/public", "sesi", "body: name, public_host, scheme"),
            item("POST", "/api/hosting/public/remove", "sesi", "body: name"),
            item("POST", "/api/proxy/create", "sesi", "body {\"hostname\",\"path_prefix\",\"port\"}"),
            item("POST", "/api/proxy/toggle", "sesi", "body {\"id\",\"enabled\"}"),
            item("POST", "/api/proxy/delete", "sesi", "body {\"id\"}"),
            item("GET", "/api/services", "baca", "daftar layanan"),
            item("GET", "/api/db", "baca", "daftar koleksi"),
            item("GET", "/api/db/items?collection=", "baca", "isi koleksi"),
            item("POST", "/api/db/set", "sesi", "body {\"collection\",\"key\",\"value\"}"),
            item("POST", "/api/db/delete", "sesi", "body {\"collection\",\"key\"}"),
            item("GET", "/api/ws/echo?token=", "sesi", "WebSocket echo"),
            item("GET", "/api/clients", "baca", "IP aktif 5 menit terakhir"),
            item("GET", "/api/sessions", "sesi", "sesi login aktif"),
            item("POST", "/api/sessions/revoke", "sesi", "body {\"id\":\"...\"}"),
            item("POST", "/api/sessions/revoke-others", "sesi", "cabut sesi lain"),
            item("GET", "/api/tokens", "sesi", "daftar API token"),
            item("POST", "/api/tokens", "sesi", "body {\"name\":\"laptop\",\"days\":30}"),
            item("POST", "/api/tokens/revoke", "sesi", "body {\"id\":1}")
        ]
    }))
}

#[derive(Deserialize)]
struct NewToken {
    name: String,
    #[serde(default = "default_token_days")]
    days: u32,
}

fn default_token_days() -> u32 {
    30
}

#[derive(Deserialize)]
struct TokenId {
    id: i64,
}

fn token_error(e: TokenError) -> Response {
    match e {
        TokenError::InvalidName => error_response(StatusCode::BAD_REQUEST, "nama token 1-40 karakter"),
        TokenError::InvalidDays => error_response(StatusCode::BAD_REQUEST, "masa berlaku 1-365 hari"),
        TokenError::TooMany => error_response(StatusCode::CONFLICT, "maksimal 20 token aktif"),
        TokenError::Internal(msg) => {
            error!(error = %msg, "kesalahan API token");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

async fn tokens_list(_auth: SessionOnly, State(engine): State<ServerEngine>) -> Response {
    match engine.auth().list_api_tokens() {
        Ok(tokens) => Json(json!({ "tokens": tokens })).into_response(),
        Err(e) => token_error(e),
    }
}

async fn tokens_create(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<NewToken>,
) -> Response {
    match engine.auth().create_api_token(&req.name, req.days) {
        Ok((id, token)) => (
            StatusCode::CREATED,
            Json(json!({ "id": id, "token": token, "note": "simpan sekarang, token tidak ditampilkan lagi" })),
        )
            .into_response(),
        Err(e) => token_error(e),
    }
}

async fn tokens_revoke(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<TokenId>,
) -> Response {
    match engine.auth().revoke_api_token(req.id) {
        Ok(true) => Json(json!({ "revoked": req.id })).into_response(),
        Ok(false) => error_response(StatusCode::NOT_FOUND, "token tidak ditemukan"),
        Err(e) => token_error(e),
    }
}

// ---------- Database developer dan tes WebSocket ----------

#[derive(Deserialize)]
struct KvQuery {
    #[serde(default)]
    collection: String,
}

#[derive(Deserialize)]
struct KvWrite {
    collection: String,
    key: String,
    value: serde_json::Value,
}

#[derive(Deserialize)]
struct KvKey {
    collection: String,
    key: String,
}

fn kv_error(e: KvError) -> Response {
    match e {
        KvError::InvalidName => error_response(StatusCode::BAD_REQUEST, "nama hanya huruf, angka, _ - . (maks 64)"),
        KvError::TooLarge => error_response(StatusCode::PAYLOAD_TOO_LARGE, "nilai maksimal 64 KB"),
        KvError::Full => error_response(StatusCode::CONFLICT, "database penuh (10000 baris)"),
        KvError::Internal(msg) => {
            error!(error = %msg, "kesalahan database");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

async fn db_collections(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.kv().collections() {
        Ok(list) => Json(json!({ "collections": list })).into_response(),
        Err(e) => kv_error(e),
    }
}

async fn db_items(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<KvQuery>,
) -> Response {
    match engine.kv().items(&q.collection) {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => kv_error(e),
    }
}

async fn db_set(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(req): Json<KvWrite>,
) -> Response {
    match engine.kv().set(&req.collection, &req.key, &req.value) {
        Ok(()) => Json(json!({ "saved": req.key })).into_response(),
        Err(e) => kv_error(e),
    }
}

async fn db_delete(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(req): Json<KvKey>,
) -> Response {
    match engine.kv().delete(&req.collection, &req.key) {
        Ok(true) => Json(json!({ "deleted": req.key })).into_response(),
        Ok(false) => error_response(StatusCode::NOT_FOUND, "data tidak ditemukan"),
        Err(e) => kv_error(e),
    }
}

/// Mengirim balik setiap pesan teks. Untuk menguji koneksi WebSocket.
async fn ws_echo(
    _auth: AuthedWs,
    ws: WebSocketUpgrade,
    State(engine): State<ServerEngine>,
) -> impl IntoResponse {
    ws.max_message_size(64 * 1024)
        .on_upgrade(move |socket| echo_session(socket, engine))
}

async fn echo_session(mut socket: WebSocket, engine: ServerEngine) {
    let mut shutdown = engine.shutdown_signal();
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if socket.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                    _ => {}
                }
            }
            _ = shutdown.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
        }
    }
}

// ---------- Fase 7: kelola sesi dan monitoring koneksi ----------

#[derive(Deserialize)]
struct SessionId {
    id: String,
}

fn session_failure(e: AuthError) -> Response {
    error!(error = ?e, "kesalahan sesi");
    error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
}

async fn sessions_list(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    headers: HeaderMap,
) -> Response {
    let token = bearer_token(&headers).unwrap_or_default();
    match engine.auth().list_sessions(&token) {
        Ok(sessions) => Json(json!({ "sessions": sessions })).into_response(),
        Err(e) => session_failure(e),
    }
}

async fn sessions_revoke(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<SessionId>,
) -> Response {
    match engine.auth().revoke_session(&req.id) {
        Ok(true) => Json(json!({ "revoked": req.id })).into_response(),
        Ok(false) => error_response(StatusCode::NOT_FOUND, "sesi tidak ditemukan"),
        Err(e) => session_failure(e),
    }
}

async fn sessions_revoke_others(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    headers: HeaderMap,
) -> Response {
    let token = bearer_token(&headers).unwrap_or_default();
    match engine.auth().revoke_other_sessions(&token) {
        Ok(count) => Json(json!({ "revoked": count })).into_response(),
        Err(e) => session_failure(e),
    }
}

// ---- Otorisasi perangkat ----

#[derive(Deserialize)]
struct DeviceRef {
    id: i64,
}

async fn devices_list(_auth: SessionOnly, State(engine): State<ServerEngine>) -> Response {
    let devices = engine.auth().list_devices();
    let required = engine.auth().device_approval_required();
    match (devices, required) {
        (Ok(devices), Ok(required)) => Json(json!({
            "devices": devices,
            "approval_required": required
        }))
        .into_response(),
        (Err(e), _) | (_, Err(e)) => session_failure(e),
    }
}

#[derive(Deserialize)]
struct ApprovalPolicy {
    approval_required: bool,
}

/// Saklar persetujuan hanya bisa diubah dari HP server, sama seperti persetujuan perangkat.
async fn devices_policy(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<ApprovalPolicy>,
) -> Response {
    if !is_same_device(peer.ip(), engine.addr().ip()) {
        return error_response(
            StatusCode::FORBIDDEN,
            "pengaturan persetujuan hanya bisa diubah dari HP yang menjalankan server",
        );
    }
    match engine.auth().set_device_approval_required(req.approval_required) {
        Ok(()) => Json(json!({ "approval_required": req.approval_required })).into_response(),
        Err(e) => session_failure(e),
    }
}

/// Persetujuan dan pencabutan hanya boleh dari HP server. Perangkat lain tidak bisa menyetujui dirinya sendiri.
fn change_device(peer: SocketAddr, engine: &ServerEngine, id: i64, status: DeviceStatus) -> Response {
    if !is_same_device(peer.ip(), engine.addr().ip()) {
        return error_response(
            StatusCode::FORBIDDEN,
            "persetujuan perangkat hanya bisa dilakukan dari HP yang menjalankan server",
        );
    }
    match engine.auth().set_device_status(id, status) {
        Ok(true) => Json(json!({ "id": id, "status": status.as_str() })).into_response(),
        Ok(false) => error_response(StatusCode::NOT_FOUND, "perangkat tidak ditemukan"),
        Err(e) => session_failure(e),
    }
}

async fn devices_approve(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<DeviceRef>,
) -> Response {
    change_device(peer, &engine, req.id, DeviceStatus::Approved)
}

async fn devices_revoke(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(req): Json<DeviceRef>,
) -> Response {
    change_device(peer, &engine, req.id, DeviceStatus::Revoked)
}

/// IP yang aktif 5 menit terakhir.
async fn clients_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    Json(json!({ "clients": engine.requests().clients(5 * 60 * 1000) })).into_response()
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    path: String,
    q: String,
    #[serde(default = "default_search_limit")]
    limit: usize,
}

fn default_search_limit() -> usize {
    50
}

#[derive(Deserialize)]
struct AnalyticsQuery {
    #[serde(default)]
    path: String,
}

/// `GET /api/storage/search?q=...&path=...&limit=...`: cari nama di bawah folder.
async fn storage_search(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<SearchQuery>,
) -> Response {
    let query = q.q.clone();
    let eng = engine.clone();
    let result = tokio::task::spawn_blocking(move || {
        eng.storage().search(&q.path, &q.q, q.limit)
    })
    .await;
    match result {
        Ok(Ok(hits)) => Json(json!({ "query": query, "hits": hits })).into_response(),
        Ok(Err(e)) => storage_error(e),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "pencarian gagal"),
    }
}

/// `GET /api/storage/analytics?path=...`: ukuran tiap isi folder, dari yang terbesar.
async fn storage_analytics(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let eng = engine.clone();
    let path = q.path.clone();
    let result = tokio::task::spawn_blocking(move || eng.storage().analytics_report(&path)).await;
    match result {
        Ok(Ok(report)) => Json(json!({
            "path": q.path,
            "total_bytes": report.total_bytes,
            "truncated": report.truncated,
            "items": report.items,
        }))
        .into_response(),
        Ok(Err(e)) => storage_error(e),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "analitik gagal"),
    }
}

/// `POST /api/storage/move?from=...&to=...`: pindah file atau folder. Tujuan tidak boleh sudah ada.
async fn storage_move(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<RenameQuery>,
) -> Response {
    match engine.storage().rename(&q.from, &q.to) {
        Ok(()) => Json(json!({ "from": q.from, "to": q.to })).into_response(),
        Err(e) => storage_error(e),
    }
}

#[derive(Deserialize)]
struct PhotoUploadQuery {
    #[serde(default)]
    album: String,
    name: String,
}

#[derive(Deserialize)]
struct PhotoListQuery {
    #[serde(default)]
    album: String,
    #[serde(default)]
    q: String,
    #[serde(default = "default_photo_limit")]
    limit: i64,
}

fn default_photo_limit() -> i64 {
    100
}

#[derive(Deserialize)]
struct PhotoIdQuery {
    id: i64,
}

#[derive(Deserialize)]
struct PhotoRestoreQuery {
    id: i64,
    version: i64,
}

fn photo_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn photo_db_error() -> Response {
    error_response(StatusCode::INTERNAL_SERVER_ERROR, "database foto gagal")
}

/// Memindahkan file lama ke folder versi. Mengembalikan path absolut tujuannya.
async fn move_to_version(
    engine: &ServerEngine,
    target: &std::path::Path,
    version_rel: &str,
) -> Result<std::path::PathBuf, StorageError> {
    let version_abs = engine.storage().resolve(version_rel)?;
    if let Some(dir) = version_abs.parent() {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| StorageError::Io(e.to_string()))?;
    }
    tokio::fs::rename(target, &version_abs)
        .await
        .map_err(|e| StorageError::Io(e.to_string()))?;
    Ok(version_abs)
}

/// Menghapus file versi yang sudah dibuang dari database.
fn remove_version_files(engine: &ServerEngine, rels: &[String]) {
    for rel in rels {
        if let Ok(p) = engine.storage().resolve(rel) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// `POST /api/photo/upload?album=...&name=...`: unggah satu foto.
/// Hasil: `created`, `unchanged`, `duplicate` (isi sama dengan foto lain), atau `versioned`
/// (nama sama, isi berbeda; versi lama disimpan).
async fn photo_upload(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<PhotoUploadQuery>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if crate::monitor::ram_critical() {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "RAM perangkat hampir habis, unggahan ditunda",
        );
    }
    if !crate::photos::valid_album(&q.album) || !crate::photos::valid_file_name(&q.name) {
        return error_response(StatusCode::BAD_REQUEST, "album atau nama file tidak valid");
    }
    let rel = format!("{}/{}/{}", crate::photos::PHOTO_DIR, q.album, q.name);
    let target = match engine.storage().resolve(&rel) {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };
    if target
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return storage_error(StorageError::InvalidPath);
    }
    if let Some(dir) = target.parent() {
        if let Err(e) = tokio::fs::create_dir_all(dir).await {
            return storage_error(StorageError::Io(e.to_string()));
        }
    }

    let declared = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > MAX_UPLOAD_BYTES) {
        return storage_error(StorageError::TooLarge);
    }

    let part = target.with_file_name(format!(
        ".photo-{}{}",
        crate::auth::random_token(),
        crate::storage::PART_SUFFIX
    ));
    let _guard = PartGuard(part.clone());
    let mut file = match tokio::fs::File::create(&part).await {
        Ok(f) => f,
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };

    let mut stream = Box::pin(body.into_data_stream());
    let mut hasher = Sha256::new();
    let mut head: Vec<u8> = Vec::with_capacity(16);
    let mut written: u64 = 0;
    let outcome: Result<(), StorageError> = loop {
        match stream.next().await {
            None => break Ok(()),
            Some(Err(e)) => {
                error!(error = %e, "unggah foto terputus");
                break Err(StorageError::Aborted);
            }
            Some(Ok(chunk)) => {
                written += chunk.len() as u64;
                if written > MAX_UPLOAD_BYTES {
                    break Err(StorageError::TooLarge);
                }
                if head.len() < 16 {
                    let take = (16 - head.len()).min(chunk.len());
                    head.extend_from_slice(&chunk[..take]);
                }
                hasher.update(&chunk);
                if let Err(e) = file.write_all(&chunk).await {
                    break Err(StorageError::Io(e.to_string()));
                }
            }
        }
    };
    let outcome = match outcome {
        Ok(()) => file.flush().await.map_err(|e| StorageError::Io(e.to_string())),
        Err(e) => Err(e),
    };
    drop(file);
    if let Err(e) = outcome {
        return storage_error(e);
    }
    if crate::photos::sniff(&head).is_none() {
        return error_response(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "file bukan gambar yang didukung",
        );
    }

    let sha = crate::photos::hex(&hasher.finalize());
    let store = engine.photos();
    let same = match store.all_by_sha(&sha) {
        Ok(v) => v,
        Err(_) => return photo_db_error(),
    };
    // Catatan yang filenya sudah dihapus (misalnya lewat File Manager) tidak dihitung duplikat.
    let dup = same
        .iter()
        .find(|d| d.path != rel && engine.storage().file_path(&d.path).is_ok());
    if let Some(d) = dup {
        return (
            StatusCode::OK,
            Json(json!({ "status": "duplicate", "of": d.path })),
        )
            .into_response();
    }
    let existing = match store.by_path(&rel) {
        Ok(v) => v,
        Err(_) => return photo_db_error(),
    };
    let now = photo_now_ms();

    match existing {
        None => {
            if let Err(e) = engine.storage().commit_upload(&part, &target) {
                return storage_error(e);
            }
            if store.insert(&rel, &sha, written, now).is_err() {
                return photo_db_error();
            }
            (
                StatusCode::CREATED,
                Json(json!({ "status": "created", "path": rel, "size": written })),
            )
                .into_response()
        }
        // Catatan ada tetapi filenya hilang: simpan lagi, riwayat versi tetap dipakai.
        Some(cur) if !target.is_file() => {
            if let Err(e) = engine.storage().commit_upload(&part, &target) {
                return storage_error(e);
            }
            if store.replace_current(cur.id, &sha, written).is_err() {
                return photo_db_error();
            }
            (
                StatusCode::CREATED,
                Json(json!({ "status": "created", "path": rel, "size": written })),
            )
                .into_response()
        }
        Some(cur) if cur.sha256 == sha => (
            StatusCode::OK,
            Json(json!({ "status": "unchanged", "path": rel })),
        )
            .into_response(),
        Some(cur) => {
            let version_rel = format!(
                "{}/{}-{}.{}",
                crate::photos::VERSION_DIR,
                cur.id,
                now,
                crate::photos::extension_of(&q.name)
            );
            let version_abs = match move_to_version(&engine, &target, &version_rel).await {
                Ok(p) => p,
                Err(e) => return storage_error(e),
            };
            if let Err(e) = engine.storage().commit_upload(&part, &target) {
                // Kembalikan file lama supaya foto tidak hilang.
                let _ = tokio::fs::rename(&version_abs, &target).await;
                return storage_error(e);
            }
            let removed = match store.add_version(cur.id, &version_rel, &cur.sha256, cur.size, now) {
                Ok(r) => r,
                Err(_) => return photo_db_error(),
            };
            if store.replace_current(cur.id, &sha, written).is_err() {
                return photo_db_error();
            }
            remove_version_files(&engine, &removed);
            (
                StatusCode::CREATED,
                Json(json!({ "status": "versioned", "path": rel, "size": written })),
            )
                .into_response()
        }
    }
}

/// `GET /api/photo/list?album=...&q=...&limit=...`: daftar foto, terbaru di atas.
async fn photo_list(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<PhotoListQuery>,
) -> Response {
    if !q.album.is_empty() && !crate::photos::valid_album(&q.album) {
        return error_response(StatusCode::BAD_REQUEST, "album tidak valid");
    }
    match engine.photos().list(&q.album, &q.q, q.limit.clamp(1, 500)) {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(_) => photo_db_error(),
    }
}

/// `GET /api/photo/file?id=...`: unduh foto asli.
async fn photo_file(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<PhotoIdQuery>,
) -> Response {
    let item = match engine.photos().get(q.id) {
        Ok(Some(i)) => i,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "foto tidak ditemukan"),
        Err(_) => return photo_db_error(),
    };
    match engine.storage().file_path(&item.path) {
        Ok(p) => send_file(p).await,
        Err(e) => storage_error(e),
    }
}

/// `GET /api/photo/versions?id=...`: versi lama sebuah foto, terbaru di atas.
async fn photo_versions(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<PhotoIdQuery>,
) -> Response {
    match engine.photos().versions(q.id) {
        Ok(v) => Json(json!({ "versions": v })).into_response(),
        Err(_) => photo_db_error(),
    }
}

/// `POST /api/photo/restore?id=...&version=...`: jadikan versi tertentu sebagai isi foto.
/// Isi yang sekarang disimpan sebagai versi baru, sehingga tidak ada yang hilang.
async fn photo_restore(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<PhotoRestoreQuery>,
) -> Response {
    let store = engine.photos();
    let cur = match store.get(q.id) {
        Ok(Some(i)) => i,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "foto tidak ditemukan"),
        Err(_) => return photo_db_error(),
    };
    let ver = match store.version(q.version) {
        Ok(Some(v)) if v.photo_id == cur.id => v,
        Ok(_) => return error_response(StatusCode::NOT_FOUND, "versi tidak ditemukan"),
        Err(_) => return photo_db_error(),
    };
    let cur_abs = match engine.storage().resolve(&cur.path) {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };
    let ver_abs = match engine.storage().resolve(&ver.version_path) {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };

    let now = photo_now_ms();
    let new_version_rel = format!(
        "{}/{}-{}.{}",
        crate::photos::VERSION_DIR,
        cur.id,
        now,
        crate::photos::extension_of(&cur.path)
    );
    let new_version_abs = match move_to_version(&engine, &cur_abs, &new_version_rel).await {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };
    if let Err(e) = tokio::fs::rename(&ver_abs, &cur_abs).await {
        let _ = tokio::fs::rename(&new_version_abs, &cur_abs).await;
        return storage_error(StorageError::Io(e.to_string()));
    }

    if store.remove_version(ver.id).is_err() {
        return photo_db_error();
    }
    let removed = match store.add_version(cur.id, &new_version_rel, &cur.sha256, cur.size, now) {
        Ok(r) => r,
        Err(_) => return photo_db_error(),
    };
    if store.replace_current(cur.id, &ver.sha256, ver.size).is_err() {
        return photo_db_error();
    }
    remove_version_files(&engine, &removed);
    Json(json!({ "status": "restored", "id": cur.id, "version": ver.id })).into_response()
}

fn hub_error(e: crate::hub::HubError) -> Response {
    use crate::hub::HubError;
    match e {
        HubError::InvalidName => error_response(StatusCode::BAD_REQUEST, "nama node tidak valid"),
        HubError::InvalidUrl => error_response(
            StatusCode::BAD_REQUEST,
            "alamat harus diawali http:// atau https://",
        ),
        HubError::Exists => error_response(StatusCode::CONFLICT, "alamat itu sudah terdaftar"),
        HubError::Full => error_response(StatusCode::CONFLICT, "daftar node sudah penuh"),
        HubError::NotFound => error_response(StatusCode::NOT_FOUND, "node tidak ditemukan"),
        HubError::Internal => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "registry node gagal")
        }
    }
}

async fn hub_nodes_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.hub().list() {
        Ok(nodes) => Json(json!({ "nodes": nodes })).into_response(),
        Err(e) => hub_error(e),
    }
}

#[derive(Deserialize)]
struct HubAddQuery {
    name: String,
    url: String,
}

/// `POST /api/hub/nodes?name=...&url=...`: daftarkan NEX lain. Hanya dari sesi admin.
async fn hub_nodes_add(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Query(q): Query<HubAddQuery>,
) -> Response {
    match engine.hub().add(&q.name, &q.url) {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))).into_response(),
        Err(e) => hub_error(e),
    }
}

#[derive(Deserialize)]
struct HubIdQuery {
    id: i64,
}

async fn hub_nodes_remove(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Query(q): Query<HubIdQuery>,
) -> Response {
    match engine.hub().remove(q.id) {
        Ok(()) => Json(json!({ "removed": q.id })).into_response(),
        Err(e) => hub_error(e),
    }
}

/// `POST /api/hub/pair`: buat kode pairing 6 digit untuk ditampilkan di layar. Hanya dari sesi admin.
async fn hub_pair_start(_auth: SessionOnly, State(engine): State<ServerEngine>) -> Response {
    let (code, expires) = engine.pairing().start();
    Json(json!({ "code": code, "expires_in_secs": expires })).into_response()
}

#[derive(Deserialize)]
struct PairRedeemQuery {
    code: String,
}

/// `POST /api/hub/pair/redeem?code=...`: tanpa login, dijaga oleh kode pairing.
/// Hasilnya token baca saja untuk NEX yang meminta pairing.
async fn hub_pair_redeem(
    State(engine): State<ServerEngine>,
    Query(q): Query<PairRedeemQuery>,
) -> Response {
    use crate::pairing::PairError;
    match engine.pairing().redeem(&q.code) {
        Ok(()) => {}
        Err(PairError::NoCode) => {
            return error_response(StatusCode::NOT_FOUND, "tidak ada kode pairing aktif")
        }
        Err(PairError::Expired) => {
            return error_response(StatusCode::GONE, "kode pairing sudah kedaluwarsa")
        }
        Err(PairError::Wrong) => {
            return error_response(StatusCode::UNAUTHORIZED, "kode pairing salah")
        }
    }
    match engine.auth().create_api_token("pairing-hub", 90) {
        Ok((id, token)) => (
            StatusCode::CREATED,
            Json(json!({ "id": id, "token": token, "read_only": true })),
        )
            .into_response(),
        Err(e) => token_error(e),
    }
}

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default = "default_history_limit")]
    limit: i64,
}

fn default_history_limit() -> i64 {
    200
}

/// `GET /api/network/history?limit=...`: riwayat request per jam dan per IP.
async fn network_history(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    match engine.connections().recent(q.limit.clamp(1, 1000)) {
        Ok(buckets) => Json(json!({ "buckets": buckets })).into_response(),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "riwayat koneksi gagal"),
    }
}

/// Status kesehatan per layanan. `ok` berarti listener TCP di alamat bind bisa dihubungi
/// (atau database bisa dibaca), bukan jaminan tiap route berfungsi. `stopped` berarti
/// layanan sengaja dimatikan. `down` berarti seharusnya jalan tapi gagal diperiksa.
#[derive(Serialize)]
struct ServiceHealth {
    id: &'static str,
    label: &'static str,
    enabled: bool,
    status: &'static str,
}

/// Mencoba TCP connect ke listener. Alamat `0.0.0.0` diganti loopback.
async fn listener_reachable(addr: SocketAddr) -> bool {
    let target = if addr.ip().is_unspecified() {
        SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), addr.port())
    } else {
        addr
    };
    matches!(
        tokio::time::timeout(
            Duration::from_millis(500),
            tokio::net::TcpStream::connect(target),
        )
        .await,
        Ok(Ok(_))
    )
}

/// Hasil health terakhir. Dipakai ulang saat mode hemat (10 detik) atau kritis (60 detik),
/// supaya pengecekan listener dan database tidak berjalan terus saat perangkat tertekan.
static HEALTH_CACHE: std::sync::Mutex<Option<(Instant, serde_json::Value)>> =
    std::sync::Mutex::new(None);

async fn dashboard_health(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let mode = engine.snapshot().await.mode;
    let (mode_name, max_age) = match mode {
        crate::monitor::Mode::Normal => ("normal", None),
        crate::monitor::Mode::Saving => ("saving", Some(Duration::from_secs(10))),
        crate::monitor::Mode::Critical => ("critical", Some(Duration::from_secs(60))),
    };
    if let Some(age) = max_age {
        let cached = HEALTH_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some((at, mut value)) = cached {
            if at.elapsed() < age {
                value["mode"] = json!(mode_name);
                value["cached"] = json!(true);
                return Json(value).into_response();
            }
        }
    }

    let server_up = engine.state().await == ServerState::Running;
    let listener_up = server_up && listener_reachable(engine.addr()).await;
    let db_ok = engine.kv().collections().is_ok();
    let items: Vec<ServiceHealth> = engine
        .services()
        .list()
        .into_iter()
        .map(|(id, enabled)| {
            let status = match id {
                ServiceId::Database => {
                    if db_ok { "ok" } else { "down" }
                }
                _ if !enabled => "stopped",
                _ => {
                    if listener_up { "ok" } else { "down" }
                }
            };
            ServiceHealth {
                id: id.key(),
                label: id.label(),
                enabled,
                status,
            }
        })
        .collect();
    let body = json!({ "services": items, "mode": mode_name, "cached": false });
    if max_age.is_some() {
        *HEALTH_CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), body.clone()));
    }
    Json(body).into_response()
}

// ---------- Fase 6: media server ----------

#[derive(Deserialize)]
struct MediaListQuery {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    q: String,
}

#[derive(Deserialize)]
struct MediaIdQuery {
    id: i64,
}

#[derive(Deserialize)]
struct StreamQuery {
    ticket: String,
}

fn media_db_error() -> Response {
    error_response(StatusCode::INTERNAL_SERVER_ERROR, "database media gagal")
}

async fn media_list(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<MediaListQuery>,
) -> Response {
    match engine.media().list(&q.kind, &q.q) {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(_) => media_db_error(),
    }
}

async fn media_scan(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let result =
        tokio::task::spawn_blocking(move || engine.media().scan(engine.storage().root())).await;
    match result {
        Ok(Ok(report)) => Json(report).into_response(),
        _ => media_db_error(),
    }
}

/// Mencari media dari tiket. Tiket ikut mati kalau sesi pembuatnya dicabut atau habis.
fn media_from_ticket(
    engine: &ServerEngine,
    token: &str,
) -> Result<crate::media::MediaItem, Response> {
    let id = match engine.media().ticket(token) {
        Some((id, session)) if engine.auth().validate(&session) => id,
        _ => return Err(error_response(StatusCode::UNAUTHORIZED, "tiket tidak berlaku")),
    };
    match engine.media().get(id) {
        Ok(Some(item)) => Ok(item),
        Ok(None) => Err(error_response(StatusCode::NOT_FOUND, "media tidak ditemukan")),
        Err(_) => Err(media_db_error()),
    }
}

/// Tiket untuk satu file, karena `<video>` tidak bisa mengirim header Authorization.
/// Tiket hanya terikat ke sesi login. API token tidak bisa membuat tiket, karena
/// tiket diperiksa lewat daftar sesi.
/// Balasan juga memuat alamat poster dan subtitle jika file pendampingnya ada.
async fn media_ticket(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<MediaIdQuery>,
    headers: HeaderMap,
) -> Response {
    let item = match engine.media().get(q.id) {
        Ok(Some(item)) => item,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "media tidak ditemukan"),
        Err(_) => return media_db_error(),
    };
    let session = bearer_token(&headers).unwrap_or_default();
    if !engine.auth().validate(&session) {
        return error_response(StatusCode::FORBIDDEN, "tiket media hanya untuk sesi login");
    }
    let ticket = engine.media().issue_ticket(q.id, &session);
    let mut body = json!({ "url_path": format!("/api/media/stream?ticket={ticket}") });
    if item.poster_path.is_some() {
        body["poster_url"] = json!(format!("/api/media/poster?ticket={ticket}"));
    }
    if item.subtitle_path.is_some() {
        body["subtitle_url"] = json!(format!("/api/media/subtitle?ticket={ticket}"));
    }
    Json(body).into_response()
}

async fn media_stream(
    State(engine): State<ServerEngine>,
    Query(q): Query<StreamQuery>,
    headers: HeaderMap,
) -> Response {
    use axum::http::header::{ACCEPT_RANGES, CONTENT_RANGE, RANGE, X_CONTENT_TYPE_OPTIONS};
    use crate::media::ByteRange;
    use tokio::io::{AsyncReadExt, AsyncSeekExt};

    let item = match media_from_ticket(&engine, &q.ticket) {
        Ok(item) => item,
        Err(res) => return res,
    };
    let path = match engine.storage().file_path(&item.path) {
        Ok(p) => p,
        Err(e) => return storage_error(e),
    };
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };
    let len = match file.metadata().await {
        Ok(m) => m.len(),
        Err(e) => return storage_error(StorageError::Io(e.to_string())),
    };
    let range = crate::media::parse_range(headers.get(RANGE).and_then(|v| v.to_str().ok()), len);
    let (status, start, count) = match range {
        ByteRange::Full => (StatusCode::OK, 0, len),
        ByteRange::Partial(a, b) => (StatusCode::PARTIAL_CONTENT, a, b - a + 1),
        ByteRange::Unsatisfiable => {
            let mut res = error_response(StatusCode::RANGE_NOT_SATISFIABLE, "range di luar file");
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{len}")) {
                res.headers_mut().insert(CONTENT_RANGE, v);
            }
            return res;
        }
    };
    if let Err(e) = file.seek(std::io::SeekFrom::Start(start)).await {
        return storage_error(StorageError::Io(e.to_string()));
    }
    let mut res = Response::new(Body::from_stream(ReaderStream::new(file.take(count))));
    *res.status_mut() = status;
    let h = res.headers_mut();
    h.insert(CONTENT_TYPE, HeaderValue::from_static(crate::media::mime_of(&item.path)));
    h.insert(CONTENT_LENGTH, HeaderValue::from(count));
    h.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if status == StatusCode::PARTIAL_CONTENT {
        let value = format!("bytes {start}-{}/{len}", start + count - 1);
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(CONTENT_RANGE, v);
        }
    }
    res
}

/// Poster dari file pendamping `Judul (2019).jpg`. Lewat tiket media yang sama dengan stream.
async fn media_poster(State(engine): State<ServerEngine>, Query(q): Query<StreamQuery>) -> Response {
    let item = match media_from_ticket(&engine, &q.ticket) {
        Ok(item) => item,
        Err(res) => return res,
    };
    let Some(rel) = item.poster_path.as_deref() else {
        return error_response(StatusCode::NOT_FOUND, "poster tidak ada");
    };
    let Some(mime) = crate::media::poster_mime(rel) else {
        return error_response(StatusCode::NOT_FOUND, "poster tidak ada");
    };
    match read_sidecar(&engine, rel).await {
        Ok(bytes) => sidecar_response(bytes, mime),
        Err(res) => res,
    }
}

/// Subtitle dalam bentuk WebVTT. SRT diubah saat disajikan, file asli tidak diubah.
async fn media_subtitle(State(engine): State<ServerEngine>, Query(q): Query<StreamQuery>) -> Response {
    let item = match media_from_ticket(&engine, &q.ticket) {
        Ok(item) => item,
        Err(res) => return res,
    };
    let Some(rel) = item.subtitle_path.as_deref() else {
        return error_response(StatusCode::NOT_FOUND, "subtitle tidak ada");
    };
    let bytes = match read_sidecar(&engine, rel).await {
        Ok(bytes) => bytes,
        Err(res) => return res,
    };
    let text = String::from_utf8_lossy(&bytes).to_string();
    let vtt = if rel.to_ascii_lowercase().ends_with(".srt") {
        crate::media::srt_to_vtt(&text)
    } else {
        text
    };
    sidecar_response(vtt.into_bytes(), "text/vtt; charset=utf-8")
}

/// Membaca file pendamping dengan batas ukuran. Path diperiksa lewat penyimpanan.
async fn read_sidecar(engine: &ServerEngine, rel: &str) -> Result<Vec<u8>, Response> {
    let path = engine.storage().file_path(rel).map_err(storage_error)?;
    let meta = tokio::fs::metadata(&path)
        .await
        .map_err(|e| storage_error(StorageError::Io(e.to_string())))?;
    if meta.len() > crate::media::MAX_SIDECAR_BYTES {
        return Err(error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "file pendamping terlalu besar",
        ));
    }
    tokio::fs::read(&path)
        .await
        .map_err(|e| storage_error(StorageError::Io(e.to_string())))
}

fn sidecar_response(bytes: Vec<u8>, mime: &'static str) -> Response {
    use axum::http::header::{CACHE_CONTROL, X_CONTENT_TYPE_OPTIONS};
    let mut res = Response::new(Body::from(bytes));
    let h = res.headers_mut();
    h.insert(CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(CACHE_CONTROL, HeaderValue::from_static("private, max-age=300"));
    res
}

// ---------- Fase 8: otomatisasi ----------

#[derive(Deserialize)]
struct AutomationNew {
    name: String,
    kind: String,
    action: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    interval_s: i64,
}

#[derive(Deserialize)]
struct AutomationIdBody {
    id: i64,
}

#[derive(Deserialize)]
struct AutomationToggle {
    id: i64,
    enabled: bool,
}

#[derive(Deserialize)]
struct BackupPasswordBody {
    password: String,
}

fn automation_error(e: crate::automation::AutoError) -> Response {
    use crate::automation::AutoError;
    match e {
        AutoError::Full => error_response(StatusCode::CONFLICT, "batas otomatisasi sudah tercapai"),
        AutoError::Invalid(msg) => error_response(StatusCode::BAD_REQUEST, msg),
        AutoError::NotFound => error_response(StatusCode::NOT_FOUND, "otomatisasi tidak ditemukan"),
        AutoError::Db(msg) => {
            error!(error = %msg, "kesalahan penyimpanan otomatisasi");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

fn automation_db_error(e: rusqlite::Error) -> Response {
    automation_error(crate::automation::AutoError::Db(e.to_string()))
}

/// Daftar otomatisasi. Rahasia dan password backup tidak pernah ikut dikirim.
async fn automations_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let list = match engine.automations().list() {
        Ok(list) => list,
        Err(e) => return automation_db_error(e),
    };
    let password_set = match engine.automations().backup_password() {
        Ok(p) => p.is_some(),
        Err(e) => return automation_db_error(e),
    };
    Json(json!({ "automations": list, "backup_password_set": password_set })).into_response()
}

/// Membuat otomatisasi. Untuk webhook, `secret` hanya dikirim sekali di balasan ini.
async fn automations_create(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<AutomationNew>,
) -> Response {
    let name = body.name.trim().to_string();
    let target = body.target.trim().to_string();
    if let Err(e) = crate::automation::validate_new(&name, &body.kind, &body.action, &target, body.interval_s) {
        return automation_error(e);
    }
    if body.action == "backup" {
        match engine.automations().backup_password() {
            Ok(Some(_)) => {}
            Ok(None) => {
                return error_response(StatusCode::BAD_REQUEST, "atur password backup dulu");
            }
            Err(e) => return automation_db_error(e),
        }
    }
    let (secret, secret_hash) = if body.kind == "webhook" {
        let s = crate::auth::random_token();
        let h = crate::automation::sha256_hex(&s);
        (Some(s), Some(h))
    } else {
        (None, None)
    };
    let interval_s = if body.kind == "schedule" { body.interval_s } else { 0 };
    let new = crate::automation::NewAutomation {
        name,
        kind: body.kind,
        action: body.action,
        target,
        interval_s,
        secret_hash,
    };
    match engine.automations().create(new, crate::scheduler::now_ms()) {
        Ok(id) => Json(json!({ "id": id, "secret": secret })).into_response(),
        Err(e) => automation_error(e),
    }
}

async fn automations_toggle(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<AutomationToggle>,
) -> Response {
    match engine.automations().set_enabled(body.id, body.enabled) {
        Ok(()) => Json(json!({ "id": body.id, "enabled": body.enabled })).into_response(),
        Err(e) => automation_error(e),
    }
}

async fn automations_delete(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<AutomationIdBody>,
) -> Response {
    match engine.automations().delete(body.id) {
        Ok(()) => Json(json!({ "id": body.id, "deleted": true })).into_response(),
        Err(e) => automation_error(e),
    }
}

/// Menjalankan sekarang dan menunggu hasilnya.
async fn automations_run(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Json(body): Json<AutomationIdBody>,
) -> Response {
    let auto = match engine.automations().get(body.id) {
        Ok(Some(a)) => a,
        Ok(None) => return automation_error(crate::automation::AutoError::NotFound),
        Err(e) => return automation_db_error(e),
    };
    let (ok, message) = crate::scheduler::run_action(&engine, &auto).await;
    if let Err(e) = engine
        .automations()
        .record_run(auto.id, "manual", ok, &message, crate::scheduler::now_ms())
    {
        return automation_db_error(e);
    }
    Json(json!({ "ok": ok, "message": message })).into_response()
}

async fn automations_runs(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.automations().runs() {
        Ok(runs) => Json(json!({ "runs": runs })).into_response(),
        Err(e) => automation_db_error(e),
    }
}

async fn automations_backup_password(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<BackupPasswordBody>,
) -> Response {
    if body.password.chars().count() < 8 {
        return error_response(StatusCode::BAD_REQUEST, "password minimal 8 karakter");
    }
    match engine.automations().set_backup_password(&body.password) {
        Ok(()) => Json(json!({ "backup_password_set": true })).into_response(),
        Err(e) => automation_db_error(e),
    }
}

/// Webhook tanpa login. Dilindungi rahasia di header `X-Nex-Secret` dan rate limit per IP.
/// Balasan `202` berarti aksi dijalankan di latar belakang.
async fn automations_webhook(
    State(engine): State<ServerEngine>,
    Path(id): Path<i64>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let now = crate::scheduler::now_ms();
    if !crate::ratelimit::allow(&format!("webhook-{}", peer.ip()), now) {
        return error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "terlalu banyak permintaan, coba lagi sebentar",
        );
    }
    let Some(secret) = headers.get("x-nex-secret").and_then(|v| v.to_str().ok()) else {
        return error_response(StatusCode::UNAUTHORIZED, "rahasia tidak berlaku");
    };
    // Tanpa rahasia dan id tidak dikenal memberi jawaban yang sama, supaya tidak bisa ditebak.
    let stored = match engine.automations().secret_hash(id) {
        Ok(Some(h)) => h,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "rahasia tidak berlaku"),
        Err(e) => return automation_db_error(e),
    };
    if crate::automation::sha256_hex(secret) != stored {
        return error_response(StatusCode::UNAUTHORIZED, "rahasia tidak berlaku");
    }
    let auto = match engine.automations().get(id) {
        Ok(Some(a)) if a.enabled && a.kind == "webhook" => a,
        Ok(_) => return error_response(StatusCode::CONFLICT, "otomatisasi nonaktif"),
        Err(e) => return automation_db_error(e),
    };
    let job_engine = engine.clone();
    tokio::spawn(async move {
        let (ok, message) = crate::scheduler::run_action(&job_engine, &auto).await;
        if let Err(e) = job_engine.automations().record_run(
            auto.id,
            "webhook",
            ok,
            &message,
            crate::scheduler::now_ms(),
        ) {
            error!(error = %e, "gagal mencatat hasil webhook");
        }
    });
    (StatusCode::ACCEPTED, Json(json!({ "queued": true }))).into_response()
}

/// Membatasi laju endpoint login, setup, dan redeem pairing per IP.
async fn rate_limit(req: Request, next: Next) -> Response {
    let guarded = matches!(
        req.uri().path(),
        "/api/auth/login" | "/api/auth/setup" | "/api/hub/pair/redeem"
    );
    if guarded {
        if let Some(ConnectInfo(peer)) = req.extensions().get::<ConnectInfo<SocketAddr>>() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if !crate::ratelimit::allow(&peer.ip().to_string(), now) {
                return error_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "terlalu banyak permintaan, coba lagi sebentar",
                );
            }
        }
    }
    next.run(req).await
}

pub fn router(engine: ServerEngine) -> Router {
    Router::new()
        .route("/", get(dashboard))
        .route("/api/health", get(health))
        .route("/api/auth/state", get(auth_state))
        .route("/api/auth/setup", post(auth_setup))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/status", get(status))
        .route("/api/dashboard/metrics", get(dashboard_metrics))
        .route("/api/dashboard/health", get(dashboard_health))
        .route("/api/storage/search", get(storage_search))
        .route("/api/storage/analytics", get(storage_analytics))
        .route("/api/storage/move", post(storage_move))
        .route("/api/photo/upload", post(photo_upload))
        .route("/api/photo/list", get(photo_list))
        .route("/api/photo/file", get(photo_file))
        .route("/api/photo/versions", get(photo_versions))
        .route("/api/photo/restore", post(photo_restore))
        .route("/api/hub/nodes", get(hub_nodes_list).post(hub_nodes_add))
        .route("/api/hub/nodes/remove", post(hub_nodes_remove))
        .route("/api/hub/pair", post(hub_pair_start))
        .route("/api/hub/pair/redeem", post(hub_pair_redeem))
        .route("/api/network/history", get(network_history))
        .route("/api/logs", get(logs))
        .route("/api/media/list", get(media_list))
        .route("/api/media/scan", post(media_scan))
        .route("/api/media/ticket", post(media_ticket))
        .route("/api/media/stream", get(media_stream))
        .route("/api/media/poster", get(media_poster))
        .route("/api/media/subtitle", get(media_subtitle))
        .route("/api/files", get(files_list))
        .route("/api/storage", get(storage_usage))
        .route("/api/files/upload", post(files_upload))
        .route("/api/files/download", get(files_download))
        .route("/api/files/mkdir", post(files_mkdir))
        .route("/api/files/delete", post(files_delete))
        .route("/api/files/rename", post(files_rename))
        .route("/api/files/copy", post(files_copy))
        .route("/api/ws", get(ws_handler))
        .route("/sites/*rest", get(site_serve))
        .route("/api/shares", get(shares_list).post(shares_create))
        .route("/api/shares/revoke", post(shares_revoke))
        .route("/s/:token", get(share_download))
        .route("/api/custom/:name", get(custom_endpoint))
        .route("/api/sites", get(sites_list).post(sites_create))
        .route("/api/sites/logs", get(sites_logs))
        .route("/api/sites/toggle", post(sites_toggle))
        .route("/api/sites/host", post(sites_host))
        .route("/api/sites/delete", post(sites_delete))
        .route("/api/services", get(services_list))
        .route("/api/services/toggle", post(services_toggle))
        .route("/api/apps", get(apps_list))
        .route("/api/apps/install", post(apps_install))
        .route("/api/apps/uninstall", post(apps_uninstall))
        .route("/api/apps/start", post(apps_start))
        .route("/api/apps/stop", post(apps_stop))
        .route("/api/apps/restart", post(apps_restart))
        .route("/api/apps/update", post(apps_update))
        .route("/api/automations", get(automations_list).post(automations_create))
        .route("/api/automations/toggle", post(automations_toggle))
        .route("/api/automations/delete", post(automations_delete))
        .route("/api/automations/run", post(automations_run))
        .route("/api/automations/runs", get(automations_runs))
        .route("/api/automations/backup-password", post(automations_backup_password))
        .route("/api/automations/webhook/:id", post(automations_webhook))
        .route("/api/db", get(db_collections))
        .route("/api/db/items", get(db_items))
        .route("/api/db/set", post(db_set))
        .route("/api/db/delete", post(db_delete))
        .route("/api/ws/echo", get(ws_echo))
        .route("/api/sessions", get(sessions_list))
        .route("/api/sessions/revoke", post(sessions_revoke))
        .route("/api/sessions/revoke-others", post(sessions_revoke_others))
        .route("/api/clients", get(clients_list))
        .route("/api/requests", get(requests_list))
        .route("/api/docs", get(api_docs))
        .route("/api/tokens", get(tokens_list).post(tokens_create))
        .route("/api/tokens/revoke", post(tokens_revoke))
        .route("/api/devices", get(devices_list))
        .route("/api/devices/approve", post(devices_approve))
        .route("/api/devices/revoke", post(devices_revoke))
        .route("/api/devices/policy", post(devices_policy))
        .merge(hosting::routes())
        .layer(middleware::from_fn_with_state(engine.clone(), host_router))
        .layer(middleware::from_fn_with_state(engine.clone(), service_gate))
        .layer(middleware::from_fn_with_state(engine.clone(), record_requests))
        .layer(middleware::from_fn(rate_limit))
        .with_state(engine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_server_device_may_setup_admin() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let lan = ip("192.168.1.10");
        assert!(is_same_device(ip("127.0.0.1"), lan));
        assert!(is_same_device(lan, lan));
        assert!(!is_same_device(ip("192.168.1.23"), lan));
        assert!(!is_same_device(ip("192.168.1.23"), ip("0.0.0.0")));
    }
}
