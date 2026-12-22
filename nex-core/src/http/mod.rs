use axum::{extract::State, routing::get, Json, Router};
use serde::Serialize;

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

pub fn router(engine: ServerEngine) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route("/api/logs", get(logs))
        .with_state(engine)
}
