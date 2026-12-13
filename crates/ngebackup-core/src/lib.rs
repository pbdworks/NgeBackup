pub mod backup;
pub mod card;
pub mod classify;
pub mod eject;
pub mod index;
pub mod mounts;
pub mod naming;
pub mod projects;
pub mod queue;
pub mod settings;
pub mod thumbs;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid project name")]
    InvalidProjectName,

    #[error("Insufficient space on destination: need {needed} bytes, available {available} bytes")]
    InsufficientSpace { needed: u64, available: u64 },

    #[error("Cannot delete source files: backup is not 100% verified")]
    UnsafeDelete,

    #[error("Eject failed: {0}")]
    EjectFailed(String),

    #[error("Backup cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, CoreError>;
