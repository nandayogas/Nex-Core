use std::time::Duration;

use axum::{
    async_trait,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequestParts, State,
    },
    http::{header::AUTHORIZATION, request::Parts, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::error;

use crate::{
    auth::{AuthError, SESSION_TTL_SECS},
    engine::{ServerEngine, ServerState, StatusView},
    logs::LogEntry,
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

/// Extractor: lolos hanya jika membawa sesi admin yang valid.
pub struct Authed;

#[async_trait]
impl FromRequestParts<ServerEngine> for Authed {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        engine: &ServerEngine,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).or_else(|| query_token(parts));
        match token {
            Some(t) if engine.auth().validate(&t) => Ok(Authed),
            _ => Err(error_response(
                StatusCode::UNAUTHORIZED,
                "sesi tidak valid atau sudah habis",
            )),
        }
    }
}

async fn auth_state(State(engine): State<ServerEngine>) -> Response {
    match engine.auth().is_setup() {
        Ok(setup) => Json(json!({ "setup": setup })).into_response(),
        Err(e) => auth_error(e),
    }
}

async fn auth_setup(
    State(engine): State<ServerEngine>,
    Json(body): Json<Credentials>,
) -> Response {
    match engine.auth().setup(&body.password) {
        Ok(()) => (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response(),
        Err(e) => auth_error(e),
    }
}

async fn auth_login(
    State(engine): State<ServerEngine>,
    Json(body): Json<Credentials>,
) -> Response {
    match engine.auth().login(&body.password) {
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

async fn server_start(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    match engine.start().await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => error_response(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn server_stop(_auth: Authed, State(engine): State<ServerEngine>) -> Response {
    let state = engine.state().await;
    if state != ServerState::Running {
        return error_response(
            StatusCode::CONFLICT,
            &format!("server tidak sedang berjalan (state {state:?})"),
        );
    }
    // Stop dijalankan di background. Jika ditunggu di sini, shutdown akan menunggu
    // request ini selesai, sedangkan request ini menunggu shutdown: saling menunggu.
    tokio::spawn(async move {
        let _ = engine.stop().await;
    });
    Json(json!({ "ok": true, "state": "STOPPING" })).into_response()
}

/// Status diambil langsung dari engine, bukan nilai tiruan.
async fn status(_auth: Authed, State(engine): State<ServerEngine>) -> Json<StatusView> {
    Json(engine.snapshot().await)
}

/// Log server nyata dari buffer engine, urut dari lama ke baru.
async fn logs(_auth: Authed, State(engine): State<ServerEngine>) -> Json<Vec<LogEntry>> {
    Json(engine.logs())
}

/// Upgrade ke WebSocket. Setelah terhubung, server mengirim snapshot tiap 2 detik.
async fn ws_handler(
    _auth: Authed,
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

pub fn router(engine: ServerEngine) -> Router {
    Router::new()
        .route("/", get(dashboard))
        .route("/api/health", get(health))
        .route("/api/auth/state", get(auth_state))
        .route("/api/auth/setup", post(auth_setup))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/status", get(status))
        .route("/api/logs", get(logs))
        .route("/api/server/start", post(server_start))
        .route("/api/server/stop", post(server_stop))
        .route("/api/ws", get(ws_handler))
        .with_state(engine)
}
