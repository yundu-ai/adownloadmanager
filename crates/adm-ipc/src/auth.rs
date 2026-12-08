use rand::RngCore;
use std::path::PathBuf;

/// Returns a per-user path for storing the local IPC bearer token (`%LOCALAPPDATA%\ADM\ipc_token`).
pub fn token_file_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("ADM").join("ipc_token")
}

/// Load or create a 256-bit random hex token used to authenticate local WebSocket connections
/// (prevents arbitrary web pages from connecting to `ws://127.0.0.1:17890`).
pub fn load_or_create_token() -> std::io::Result<String> {
    let path = token_file_path();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 32 {
            return Ok(trimmed.to_string());
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    std::fs::write(&path, &token)?;
    Ok(token)
}

/// Verify whether a WebSocket `Origin` header belongs to a trusted browser extension context.
pub fn is_trusted_extension_origin(origin: Option<&str>) -> bool {
    let Some(o) = origin else {
        // Non-browser local CLI clients may omit Origin (they still must present the bearer token).
        return true;
    };
    o.starts_with("chrome-extension://")
        || o.starts_with("moz-extension://")
        || o.starts_with("extension://")
}
