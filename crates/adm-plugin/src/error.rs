use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Schema validation failed: {0:?}")]
    Validation(Vec<String>),
    #[error("Plugin not found: {0}")]
    NotFound(String),
    #[error("Invalid plugin package: {0}")]
    InvalidPackage(String),
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    #[error("Runtime error: {0}")]
    Runtime(String),
    #[error("Timeout exceeded ({0}ms)")]
    Timeout(u64),
    #[error("Store error: {0}")]
    Store(#[from] adm_store::StoreError),
}

pub type Result<T> = std::result::Result<T, PluginError>;
