use std::net::{SocketAddr, TcpListener};

use nex_core::{
    engine::{ServerEngine, ServerState},
    error::CoreError,
};

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

#[tokio::test]
async fn start_then_stop() {
    let engine = ServerEngine::new(addr(18080));

    engine.start().await.unwrap();
    assert_eq!(engine.state().await, ServerState::Running);

    engine.stop().await.unwrap();
    assert_eq!(engine.state().await, ServerState::Stopped);
}

#[tokio::test]
async fn double_start_is_rejected() {
    let engine = ServerEngine::new(addr(18081));

    engine.start().await.unwrap();
    let second = engine.start().await;
    assert!(matches!(second, Err(CoreError::InvalidState(ServerState::Running))));

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn stop_when_not_running_is_rejected() {
    let engine = ServerEngine::new(addr(18082));
    let result = engine.stop().await;
    assert!(matches!(result, Err(CoreError::InvalidState(ServerState::Stopped))));
}

#[tokio::test]
async fn bind_failure_sets_error_not_running() {
    // Port dipakai proses lain (di sini: listener ini).
    let _blocker = TcpListener::bind(addr(18083)).unwrap();

    let engine = ServerEngine::new(addr(18083));
    assert!(engine.start().await.is_err());
    assert_eq!(engine.state().await, ServerState::Error);
    assert!(engine.last_error().await.is_some());
}

#[tokio::test]
async fn restart_after_stop() {
    let engine = ServerEngine::new(addr(18084));

    engine.start().await.unwrap();
    engine.restart().await.unwrap();
    assert_eq!(engine.state().await, ServerState::Running);

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn start_recovers_from_error_state() {
    let blocker = TcpListener::bind(addr(18085)).unwrap();
    let engine = ServerEngine::new(addr(18085));

    assert!(engine.start().await.is_err());
    assert_eq!(engine.state().await, ServerState::Error);

    drop(blocker); // lepas port, lalu coba lagi
    engine.start().await.unwrap();
    assert_eq!(engine.state().await, ServerState::Running);
    assert!(engine.last_error().await.is_none());

    engine.stop().await.unwrap();
}

#[tokio::test]
async fn logs_record_start_and_stop() {
    let engine = ServerEngine::new(addr(18086));

    engine.start().await.unwrap();
    engine.stop().await.unwrap();

    let msgs: Vec<String> = engine.logs().into_iter().map(|e| e.message).collect();
    assert!(msgs.iter().any(|m| m.contains("RUNNING")));
    assert!(msgs.iter().any(|m| m.contains("STOPPING")));
    assert!(msgs.iter().any(|m| m.contains("STOPPED")));
}

#[tokio::test]
async fn logs_record_bind_failure_as_error() {
    let _blocker = TcpListener::bind(addr(18087)).unwrap();
    let engine = ServerEngine::new(addr(18087));

    assert!(engine.start().await.is_err());

    let errors: Vec<_> = engine.logs().into_iter().filter(|e| e.level == "ERROR").collect();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("gagal bind"));
}
