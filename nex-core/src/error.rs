use crate::engine::ServerState;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("operasi tidak valid pada state {0:?}")]
    InvalidState(ServerState),

    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
}
