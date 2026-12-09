use rand::RngCore;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

/// Returns a per-user path for storing the local IPC bearer token across Windows, macOS, and Linux.
pub fn token_file_path() -> PathBuf {
    adm_platform::ipc_token_path()
}

/// Load or atomically create a 256-bit random hex token used to authenticate local WebSocket
/// connections. Uses `create_new` so concurrent startups (e.g. GUI + daemon) converge on the
/// exact same token instead of overwriting each other.
pub fn load_or_create_token() -> std::io::Result<String> {
    let path = token_file_path();
    if let Some(existing) = read_valid_token(&path) {
        return Ok(existing);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);

    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => {
            f.write_all(token.as_bytes())?;
            f.sync_all()?;
            Ok(token)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Some(existing) = read_valid_token(&path) {
                return Ok(existing);
            }
            // Existing file was empty or corrupt; replace atomically via write+rename.
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, &token)?;
            let _ = std::fs::rename(&tmp, &path);
            Ok(token)
        }
        Err(e) => Err(e),
    }
}

fn read_valid_token(path: &PathBuf) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    (trimmed.len() >= 32).then(|| trimmed.to_string())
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

/// Authorize a local WebSocket connection handshake (ADR-0004):
/// - Arbitrary web origins (`http://`, `https://`, etc.) are always rejected to block CSRF.
/// - Every client (both browser extensions and local GUI/CLI clients) MUST present the valid
///   local bearer token; browser extensions bootstrap the token over OS-authenticated Native Messaging.
pub fn is_authorized_ws_client(
    origin: Option<&str>,
    query_token: Option<&str>,
    expected_token: &str,
) -> bool {
    if query_token != Some(expected_token) {
        return false;
    }
    match origin {
        Some(o) => is_trusted_extension_origin(Some(o)),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_origin_and_bearer_token_policy() {
        let secret = "deadbeef0123456789abcdef01234567";
        // Extension without token must be rejected (prevents spoofed Origin bypass)
        assert!(!is_authorized_ws_client(
            Some("chrome-extension://abcdefghijklmnop"),
            None,
            secret
        ));
        // Extension with valid token is allowed
        assert!(is_authorized_ws_client(
            Some("chrome-extension://abcdefghijklmnop"),
            Some(secret),
            secret
        ));
        assert!(is_authorized_ws_client(
            Some("moz-extension://1234-5678"),
            Some(secret),
            secret
        ));
        // Arbitrary web origin is ALWAYS rejected even with token
        assert!(!is_authorized_ws_client(
            Some("https://evil.example"),
            Some(secret),
            secret
        ));
        // Non-browser local client requires exact token
        assert!(!is_authorized_ws_client(None, None, secret));
        assert!(!is_authorized_ws_client(None, Some("wrong"), secret));
        assert!(is_authorized_ws_client(None, Some(secret), secret));
    }
}
