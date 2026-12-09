use rand::RngCore;
use std::path::PathBuf;

/// Returns a per-user path for storing the local IPC bearer token across Windows, macOS, and Linux.
pub fn token_file_path() -> PathBuf {
    adm_platform::ipc_token_path()
}

/// Load or create a 256-bit random hex token used to authenticate local WebSocket connections
/// (prevents arbitrary web pages or unauthorized clients from controlling `adm-daemon`).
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
        return false;
    };
    o.starts_with("chrome-extension://")
        || o.starts_with("moz-extension://")
        || o.starts_with("extension://")
}

/// Authorize a local WebSocket connection handshake:
/// - Arbitrary web origins (`http://`, `https://`, etc.) are always rejected to block CSRF.
/// - Trusted browser extensions (`chrome-extension://`, `moz-extension://`, `extension://`) are allowed.
/// - Non-browser local clients omitting `Origin` (GUI, CLI, tests) MUST present the valid bearer token.
pub fn is_authorized_ws_client(
    origin: Option<&str>,
    query_token: Option<&str>,
    expected_token: &str,
) -> bool {
    match origin {
        Some(o) => is_trusted_extension_origin(Some(o)),
        None => query_token == Some(expected_token),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_origin_and_bearer_token_policy() {
        let secret = "deadbeef0123456789abcdef01234567";
        assert!(is_authorized_ws_client(
            Some("chrome-extension://abcdefghijklmnop"),
            None,
            secret
        ));
        assert!(is_authorized_ws_client(
            Some("moz-extension://1234-5678"),
            None,
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("https://evil.example"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(None, None, secret));
        assert!(!is_authorized_ws_client(None, Some("wrong"), secret));
        assert!(is_authorized_ws_client(None, Some(secret), secret));
    }
}
