use std::error::Error;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AdmError {
    #[error("HTTP error: {}", format_error_chain(.0))]
    Http(#[from] reqwest::Error),

    #[error("invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("unexpected HTTP status {status} for {url}")]
    HttpStatus { status: u16, url: String },

    #[error("remote resource changed during resume (expected validator {expected}, got {actual})")]
    ResourceModified { expected: String, actual: String },

    #[error("download cancelled")]
    Cancelled,

    #[error("target file already exists: {} (partial data kept at {})", target.display(), part_path.display())]
    FileConflict { target: PathBuf, part_path: PathBuf },

    #[error("download failed after {attempts} attempts: {reason}")]
    RetriesExhausted { attempts: u32, reason: String },

    #[error("connection stalled on segment {segment_id} (no data for {timeout_ms}ms)")]
    Stalled { segment_id: u64, timeout_ms: u64 },

    #[error("protocol error: {0}")]
    Protocol(String),
}

pub type Result<T> = std::result::Result<T, AdmError>;

/// Formats an error together with its full `source()` cause chain so network errors report
/// exact root causes (DNS, TCP refused, proxy failure, TLS handshake, timeout, etc.).
pub fn format_error_chain(err: &dyn Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut current = err.source();
    while let Some(src) = current {
        let s = src.to_string();
        if !parts.last().is_some_and(|p| p.contains(&s)) {
            parts.push(s);
        }
        current = src.source();
    }
    parts.join(" -> ")
}
