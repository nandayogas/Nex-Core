use std::time::Duration;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use serde::Serialize;
use serde_json::json;

use crate::{
    engine::{ServerEngine, StatusView},
    logs::LogEntry,
};

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Status diambil langsung dari engine, bukan nilai tiruan.
async fn status(State(engine): State<ServerEngine>) -> Json<StatusView> {
    Json(engine.snapshot().await)
}

/// Log server nyata dari buffer engine, urut dari lama ke baru.
async fn logs(State(engine): State<ServerEngine>) -> Json<Vec<LogEntry>> {
    Json(engine.logs())
}

/// Upgrade ke WebSocket. Setelah terhubung, server mengirim snapshot tiap 2 detik.
async fn ws_handler(ws: WebSocketUpgrade, State(engine): State<ServerEngine>) -> impl IntoResponse {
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
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route("/api/logs", get(logs))
        .route("/api/ws", get(ws_handler))
        .with_state(engine)
}
