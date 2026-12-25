use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("operation cancelled")]
    Cancelled,

    #[error("invalid hotkey: {0}")]
    InvalidHotKey(String),

    #[error("hotkey registration failed: {0}")]
    HotKeyRegistrationFailed(String),

    #[error("clipboard error: {0}")]
    Clipboard(String),

    #[error("platform error: {0}")]
    Platform(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
