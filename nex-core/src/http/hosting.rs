//! Handler Phase 10: banyak domain per situs, reverse proxy, dan deploy dari GitHub.
//! Modul ini anak dari `http`, jadi helper dan extractor di `mod.rs` bisa dipakai langsung.

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Query, Request, State},
    http::{HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use tracing::{error, info};

use super::{error_response, site_error, Authed, SessionOnly};
use crate::{
    deploy::{self, DeployError, DeployReport, Sink},
    engine::{ServerEngine, ServerState},
    proxy::{self, ProxyError, ProxyRoute},
    services::ServiceId,
    sites::SiteError,
    storage::{Storage, StorageError, PART_SUFFIX},
};

pub(super) fn routes() -> Router<ServerEngine> {
    Router::new()
        .route("/api/sites/domains", get(domains_list))
        .route("/api/sites/domains/add", post(domains_add))
        .route("/api/sites/domains/remove", post(domains_remove))
        .route("/api/sites/deploy", post(sites_deploy))
        .route("/api/proxy", get(proxy_list))
        .route("/api/proxy/create", post(proxy_create))
        .route("/api/proxy/toggle", post(proxy_toggle))
        .route("/api/proxy/delete", post(proxy_delete))
        .route("/api/hosting/status", get(hosting_status))
        .route("/api/hosting/health", get(hosting_health))
        .route("/api/hosting/public", post(hosting_public_set))
        .route("/api/hosting/public/remove", post(hosting_public_remove))
}

// ---------- Banyak domain ----------

#[derive(Deserialize)]
struct SiteQuery {
    name: String,
}

#[derive(Deserialize)]
struct SiteDomain {
    name: String,
    hostname: String,
}

fn domain_error(e: SiteError) -> Response {
    match e {
        SiteError::InvalidName => error_response(
            StatusCode::BAD_REQUEST,
            "hostname tidak valid (huruf kecil, angka, - dan ., bukan IP atau localhost)",
        ),
        other => site_error(other),
    }
}

fn domains_reply(engine: &ServerEngine, name: &str) -> Response {
    match engine.sites().domains(name) {
        Ok(domains) => Json(json!({ "name": name, "domains": domains })).into_response(),
        Err(e) => site_error(e),
    }
}

async fn domains_list(
    _auth: Authed,
    State(engine): State<ServerEngine>,
    Query(q): Query<SiteQuery>,
) -> Response {
    match engine.sites().exists(&q.name) {
        Ok(true) => domains_reply(&engine, &q.name),
        Ok(false) => site_error(SiteError::NotFound),
        Err(e) => site_error(e),
    }
}

async fn domains_add(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteDomain>,
) -> Response {
    if let Err(e) = engine.sites().add_domain(&body.name, &body.hostname) {
        return domain_error(e);
    }
    domains_reply(&engine, &body.name)
}

async fn domains_remove(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<SiteDomain>,
) -> Response {
    if let Err(e) = engine.sites().remove_domain(&body.name, &body.hostname) {
        return site_error(e);
    }
    domains_reply(&engine, &body.name)
}

// ---------- Deploy dari GitHub ----------

#[derive(Deserialize)]
struct DeployBody {
    name: String,
    repo: String,
    #[serde(default = "default_branch")]
    branch: String,
}

fn default_branch() -> String {
    "main".to_string()
}

/// Menulis file hasil ekstraksi ke `sites/<nama>` lewat penyimpanan NEX.
/// File dengan nama sama ditimpa, file lain di folder situs dibiarkan.
struct StorageSink<'a> {
    storage: &'a Storage,
    base: String,
}

static DEPLOY_SEQ: AtomicU64 = AtomicU64::new(0);

impl Sink for StorageSink<'_> {
    fn dir(&mut self, rel: &str) -> Result<(), DeployError> {
        match self.storage.create_dir(&format!("{}/{rel}", self.base)) {
            Ok(()) | Err(StorageError::AlreadyExists) => Ok(()),
            Err(e) => Err(DeployError::Storage(format!("{e:?}"))),
        }
    }

    fn file(&mut self, rel: &str, data: &[u8]) -> Result<(), DeployError> {
        let parts: Vec<&str> = rel.split('/').collect();
        let mut prefix = String::new();
        for part in &parts[..parts.len() - 1] {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            self.dir(&prefix)?;
        }

        let full = format!("{}/{rel}", self.base);
        let target: PathBuf = self
            .storage
            .resolve(&full)
            .map_err(|e| DeployError::Storage(format!("{e:?}")))?;
        if target
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(DeployError::Storage("symlink tidak boleh ditimpa".into()));
        }

        // Tulis ke file sementara dulu, lalu ganti. Sufiks `.nex-part` tidak bisa diunduh.
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = DEPLOY_SEQ.fetch_add(1, Ordering::Relaxed);
        let part = target.with_file_name(format!(".deploy-{stamp}-{seq}{PART_SUFFIX}"));
        if let Err(e) = std::fs::write(&part, data) {
            let _ = std::fs::remove_file(&part);
            return Err(DeployError::Storage(e.to_string()));
        }
        if let Err(e) = std::fs::rename(&part, &target) {
            let _ = std::fs::remove_file(&part);
            return Err(DeployError::Storage(e.to_string()));
        }
        Ok(())
    }
}

fn deploy_blocking(
    engine: &ServerEngine,
    name: &str,
    repo: &str,
    branch: &str,
) -> Result<DeployReport, DeployError> {
    let archive = deploy::download(repo, branch)?;
    let base = format!("sites/{name}");
    let _ = engine.storage().create_dir("sites");
    let _ = engine.storage().create_dir(&base);
    let mut sink = StorageSink {
        storage: engine.storage(),
        base,
    };
    deploy::extract(&archive, &mut sink)
}

fn deploy_error(e: DeployError) -> Response {
    match e {
        DeployError::Download(msg) => {
            error!(error = %msg, "gagal mengunduh repo untuk deploy");
            error_response(
                StatusCode::BAD_GATEWAY,
                "gagal mengunduh repo. Pastikan repo publik dan branch-nya ada.",
            )
        }
        DeployError::BadZip => {
            error_response(StatusCode::BAD_GATEWAY, "arsip dari GitHub tidak valid")
        }
        DeployError::TooLarge => error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "arsip atau isi repo melewati batas (50 MiB terkompresi, 200 MiB isi, 5000 file)",
        ),
        DeployError::Storage(msg) => {
            error!(error = %msg, "gagal menulis file situs saat deploy");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "gagal menulis file situs")
        }
    }
}

async fn sites_deploy(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<DeployBody>,
) -> Response {
    if !deploy::valid_repo(&body.repo) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "repo harus berbentuk owner/nama (huruf, angka, -, _, .)",
        );
    }
    if !deploy::valid_branch(&body.branch) {
        return error_response(StatusCode::BAD_REQUEST, "nama branch tidak valid");
    }
    match engine.sites().exists(&body.name) {
        Ok(true) => {}
        Ok(false) => return site_error(SiteError::NotFound),
        Err(e) => return site_error(e),
    }

    let worker = engine.clone();
    let (name, repo, branch) = (body.name.clone(), body.repo.clone(), body.branch.clone());
    // Unduhan dan ekstraksi memblokir, jadi dijalankan di thread khusus.
    let result = tokio::task::spawn_blocking(move || {
        deploy_blocking(&worker, &name, &repo, &branch)
    })
    .await;

    match result {
        Ok(Ok(report)) => {
            info!(site = %body.name, repo = %body.repo, branch = %body.branch, files = report.files, "deploy situs selesai");
            let _ = engine.sites().record_deploy(
                &body.name,
                "github",
                "ok",
                &format!("{}@{}, {} berkas", body.repo, body.branch, report.files),
            );
            Json(json!({
                "name": body.name,
                "repo": body.repo,
                "branch": body.branch,
                "files": report.files,
                "bytes": report.bytes,
            }))
            .into_response()
        }
        Ok(Err(e)) => {
            let _ = engine.sites().record_deploy(&body.name, "github", "error", "deploy gagal");
            deploy_error(e)
        }
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal"),
    }
}

// ---------- Reverse proxy ----------

#[derive(Deserialize)]
struct ProxyNew {
    hostname: String,
    #[serde(default = "root_prefix")]
    path_prefix: String,
    port: u16,
}

fn root_prefix() -> String {
    "/".to_string()
}

#[derive(Deserialize)]
struct ProxyIdBody {
    id: i64,
}

#[derive(Deserialize)]
struct ProxyToggle {
    id: i64,
    enabled: bool,
}

fn proxy_error(e: ProxyError) -> Response {
    match e {
        ProxyError::Invalid(msg) => error_response(StatusCode::BAD_REQUEST, msg),
        ProxyError::Exists => error_response(
            StatusCode::CONFLICT,
            "rute untuk hostname dan path ini sudah ada",
        ),
        ProxyError::NotFound => error_response(StatusCode::NOT_FOUND, "rute tidak ditemukan"),
        ProxyError::Full => error_response(StatusCode::CONFLICT, "jumlah rute proxy sudah maksimal"),
        ProxyError::Upstream => {
            error_response(StatusCode::BAD_GATEWAY, "aplikasi tujuan tidak merespons")
        }
        ProxyError::BadResponse => error_response(
            StatusCode::BAD_GATEWAY,
            "respons aplikasi tujuan tidak valid",
        ),
        ProxyError::TooLarge => error_response(
            StatusCode::BAD_GATEWAY,
            "respons aplikasi tujuan terlalu besar",
        ),
        ProxyError::Internal(msg) => {
            error!(error = %msg, "kesalahan registry proxy");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
        }
    }
}

async fn proxy_list(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.proxy().list() {
        Ok(routes) => Json(json!({ "routes": routes })).into_response(),
        Err(e) => proxy_error(e),
    }
}

async fn proxy_create(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<ProxyNew>,
) -> Response {
    // Port server sendiri ditolak supaya proxy tidak meneruskan permintaan ke dirinya sendiri.
    if body.port == engine.addr().port() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "port itu dipakai server NEX sendiri",
        );
    }
    match engine
        .proxy()
        .create(&body.hostname, &body.path_prefix, body.port)
    {
        Ok(route) => (StatusCode::CREATED, Json(json!({ "route": route }))).into_response(),
        Err(e) => proxy_error(e),
    }
}

async fn proxy_toggle(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<ProxyToggle>,
) -> Response {
    match engine.proxy().set_enabled(body.id, body.enabled) {
        Ok(()) => Json(json!({ "id": body.id, "enabled": body.enabled })).into_response(),
        Err(e) => proxy_error(e),
    }
}

async fn proxy_delete(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<ProxyIdBody>,
) -> Response {
    match engine.proxy().delete(body.id) {
        Ok(()) => Json(json!({ "id": body.id, "deleted": true })).into_response(),
        Err(e) => proxy_error(e),
    }
}

/// Rute proxy aktif yang cocok dengan host dan path, jika ada.
pub(super) fn matching_route(engine: &ServerEngine, host: &str, path: &str) -> Option<ProxyRoute> {
    engine.proxy().match_route(host, path).ok().flatten()
}

/// Meneruskan request ke aplikasi lokal dan mengembalikan respons upstream apa adanya.
pub(super) async fn proxy_request(engine: ServerEngine, route: ProxyRoute, req: Request) -> Response {
    if !engine.services().is_enabled(ServiceId::WebsiteHosting) {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "hosting situs sedang nonaktif");
    }
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_default();
    let (parts, body) = req.into_parts();
    let bytes = match to_bytes(body, proxy::MAX_REQUEST_BYTES).await {
        Ok(b) => b,
        Err(_) => {
            return error_response(StatusCode::PAYLOAD_TOO_LARGE, "body permintaan terlalu besar")
        }
    };
    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_string(), v.to_string())))
        .collect();
    let target = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let method = parts.method.as_str().to_string();

    match proxy::forward(route.port, &method, &target, &headers, &bytes, &peer).await {
        Ok(upstream) => {
            // Hanya path yang dicatat, tanpa query string.
            info!(route = route.id, method = %method, path = %parts.uri.path(), status = upstream.status, "proxy");
            let mut builder = Response::builder().status(
                StatusCode::from_u16(upstream.status).unwrap_or(StatusCode::BAD_GATEWAY),
            );
            for (k, v) in &upstream.headers {
                if let (Ok(name), Ok(value)) =
                    (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(v))
                {
                    builder = builder.header(name, value);
                }
            }
            builder
                .body(Body::from(upstream.body))
                .unwrap_or_else(|_| error_response(StatusCode::BAD_GATEWAY, "respons tidak valid"))
        }
        Err(e) => proxy_error(e),
    }
}

// ---------- Hosting publik, Phase 1 ----------
// Hanya konfigurasi dan status. Tidak membuka port, tidak membuat tunnel, dan tidak
// mempublikasikan situs. Tunnel menyusul di Phase 2.

#[derive(Deserialize)]
struct PublicBody {
    name: String,
    public_host: String,
    #[serde(default = "default_scheme")]
    scheme: String,
}

#[derive(Deserialize)]
struct PublicRemoveBody {
    name: String,
}

fn default_scheme() -> String {
    "https".to_string()
}

/// Status setiap situs. Kesalahan database dikembalikan, tidak ditelan.
fn site_rows(engine: &ServerEngine) -> Result<Vec<serde_json::Value>, SiteError> {
    let sites = engine.sites().list()?;
    let public = engine.sites().public_all()?;
    sites
        .iter()
        .map(|site| -> Result<serde_json::Value, SiteError> {
            let domains = engine.sites().domains(&site.name)?;
            let config = public.iter().find(|p| p.site == site.name);
            Ok(json!({
                "name": site.name,
                "active": site.active,
                "domains": domains,
                "ready": site.active && !domains.is_empty(),
                "public": config,
                "visits_logged": engine.sites().access_count(&site.name)?,
                "last_deploy": engine.sites().last_deploy(&site.name)?,
            }))
        })
        .collect()
}

/// (server berjalan, listener bisa dihubungi). Memakai pemeriksaan yang sama dengan dashboard.
async fn listener_state(engine: &ServerEngine) -> (bool, bool) {
    let running = engine.state().await == ServerState::Running;
    let reachable = running && super::listener_reachable(engine.addr()).await;
    (running, reachable)
}

/// `GET /api/hosting/status`: listener, situs, hostname, konfigurasi publik, kunjungan, dan deploy terakhir.
async fn hosting_status(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let (running, reachable) = listener_state(&engine).await;
    match site_rows(&engine) {
        Ok(sites) => Json(json!({
            "service": { "enabled": engine.services().is_enabled(ServiceId::WebsiteHosting) },
            "listener": {
                "running": running,
                "reachable": reachable,
                "addr": engine.addr().to_string(),
            },
            "sites": sites,
        }))
        .into_response(),
        Err(e) => site_error(e),
    }
}

/// `GET /api/hosting/health`: status layanan hosting dan jumlah situs tanpa domain.
async fn hosting_health(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let enabled = engine.services().is_enabled(ServiceId::WebsiteHosting);
    let (_, reachable) = listener_state(&engine).await;
    let rows = match site_rows(&engine) {
        Ok(rows) => rows,
        Err(e) => return site_error(e),
    };
    let total = rows.len();
    let active = rows.iter().filter(|r| r["active"] == true).count();
    let without_domain = rows
        .iter()
        .filter(|r| r["domains"].as_array().map_or(true, |d| d.is_empty()))
        .count();
    let status = if !enabled {
        "stopped"
    } else if reachable {
        "ok"
    } else {
        "down"
    };
    Json(json!({
        "status": status,
        "listener": reachable,
        "sites_total": total,
        "sites_active": active,
        "sites_without_domain": without_domain,
    }))
    .into_response()
}

/// `POST /api/hosting/public`: simpan hostname publik untuk satu situs. Tidak mempublikasikan apa pun.
async fn hosting_public_set(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<PublicBody>,
) -> Response {
    if !crate::sites::valid_hostname(&body.public_host) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "hostname publik tidak valid (huruf kecil, angka, - dan ., bukan IP atau localhost)",
        );
    }
    if body.scheme != "https" && body.scheme != "http" {
        return error_response(StatusCode::BAD_REQUEST, "scheme harus http atau https");
    }
    match engine.sites().set_public(&body.name, &body.public_host, &body.scheme) {
        Ok(config) => Json(json!({ "public": config })).into_response(),
        Err(SiteError::Exists) => {
            error_response(StatusCode::CONFLICT, "hostname publik sudah dipakai situs lain")
        }
        Err(e) => site_error(e),
    }
}

/// `POST /api/hosting/public/remove`: hapus konfigurasi hostname publik satu situs.
async fn hosting_public_remove(
    _auth: SessionOnly,
    State(engine): State<ServerEngine>,
    Json(body): Json<PublicRemoveBody>,
) -> Response {
    match engine.sites().remove_public(&body.name) {
        Ok(()) => Json(json!({ "name": body.name, "public": null })).into_response(),
        Err(e) => site_error(e),
    }
}
