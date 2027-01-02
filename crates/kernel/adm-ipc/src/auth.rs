use rand::Rng;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Returns a per-user path for storing the local IPC bearer token across Windows, macOS, and Linux.
pub fn token_file_path() -> PathBuf {
    adm_platform::ipc_token_path()
}

/// Load or atomically create a 256-bit random hex token used to authenticate local WebSocket
/// connections. Writes the complete token to a private (`0o600` on Unix) temporary file first
/// and publishes it atomically via `hard_link` so concurrent startups (e.g. GUI + daemon)
/// converge on the exact same token without observing a 0-byte file.
pub fn load_or_create_token() -> std::io::Result<String> {
    let path = token_file_path();
    load_or_create_token_at(&path)
}

fn load_or_create_token_at(path: &Path) -> std::io::Result<String> {
    if let Some(existing) = read_valid_token(path) {
        return Ok(existing);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);

    let tmp = write_private_temp_token(path, &token)?;
    match std::fs::hard_link(&tmp, path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&tmp);
            Ok(token)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Some(existing) = read_valid_token_with_retry(path) {
                let _ = std::fs::remove_file(&tmp);
                return Ok(existing);
            }
            // Existing file is genuinely empty or corrupt; replace atomically via rename.
            std::fs::rename(&tmp, path)?;
            Ok(read_valid_token(path).unwrap_or(token))
        }
        Err(_) => {
            // Fallback for filesystems that do not support hard links.
            let _ = std::fs::remove_file(&tmp);
            create_token_direct_fallback(path, &token)
        }
    }
}

fn write_private_temp_token(path: &Path, token: &str) -> std::io::Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ipc_token");
    let mut rand_suffix = [0u8; 8];
    rand::rng().fill_bytes(&mut rand_suffix);
    let tmp = parent.join(format!(
        "{}.{}.{}.tmp",
        base,
        std::process::id(),
        hex::encode(rand_suffix)
    ));

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if let Err(err) = f.write_all(token.as_bytes()).and_then(|()| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(tmp)
}

fn create_token_direct_fallback(path: &Path, token: &str) -> std::io::Result<String> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    match opts.open(path) {
        Ok(mut f) => {
            f.write_all(token.as_bytes())?;
            f.sync_all()?;
            Ok(token.to_string())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Some(existing) = read_valid_token_with_retry(path) {
                return Ok(existing);
            }
            let tmp = write_private_temp_token(path, token)?;
            std::fs::rename(&tmp, path)?;
            Ok(read_valid_token(path).unwrap_or_else(|| token.to_string()))
        }
        Err(e) => Err(e),
    }
}

fn read_valid_token_with_retry(path: &Path) -> Option<String> {
    if let Some(existing) = read_valid_token(path) {
        return Some(existing);
    }
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(10));
        if let Some(existing) = read_valid_token(path) {
            return Some(existing);
        }
    }
    None
}

fn read_valid_token(path: &Path) -> Option<String> {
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
        || o.starts_with("safari-web-extension://")
}

/// Verify whether a WebSocket `Origin` header belongs to the native desktop client (ADR-0004 & ADR-0011).
/// Native Ironside desktop and CLI clients connect over native Rust WebSockets with NO `Origin` header.
/// Deprecated Tauri origins and arbitrary `http://localhost:*` / `http://127.0.0.1:*` web origins
/// are strictly rejected to prevent local web page CSRF.
pub fn is_trusted_desktop_origin(origin: Option<&str>) -> bool {
    origin.is_none()
}

/// Authorize a local WebSocket connection handshake (ADR-0004 & ADR-0011):
/// - Arbitrary web origins (`http://`, `https://`, `tauri://`, etc.) are always rejected to block CSRF.
/// - Every client (extensions, native Ironside desktop, CLI) MUST present the valid local bearer token;
///   browser extensions bootstrap the token over OS-authenticated Native Messaging.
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
        None => is_trusted_desktop_origin(None),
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
        // Trusted extension origins with valid token are allowed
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
        assert!(is_authorized_ws_client(
            Some("extension://opera-ext-id"),
            Some(secret),
            secret
        ));
        assert!(is_authorized_ws_client(
            Some("safari-web-extension://abcd-efgh"),
            Some(secret),
            secret
        ));
        // Deprecated Tauri origins and broad localhost/127.0.0.1 web origins MUST be rejected even with token
        assert!(!is_authorized_ws_client(
            Some("tauri://localhost"),
            None,
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("tauri://localhost"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("http://tauri.localhost"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("https://tauri.localhost"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("http://localhost:1420"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("http://127.0.0.1:5173"),
            Some(secret),
            secret
        ));
        // Spoofed localhost / arbitrary web origin is ALWAYS rejected even with token
        assert!(!is_authorized_ws_client(
            Some("http://localhost.evil.example"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("tauri://evil.example"),
            Some(secret),
            secret
        ));
        assert!(!is_authorized_ws_client(
            Some("https://evil.example"),
            Some(secret),
            secret
        ));
        // Native Ironside desktop / CLI client (no Origin header) requires exact token
        assert!(!is_authorized_ws_client(None, None, secret));
        assert!(!is_authorized_ws_client(None, Some("wrong"), secret));
        assert!(is_authorized_ws_client(None, Some(secret), secret));
    }

    fn unique_test_dir(tag: &str) -> PathBuf {
        let mut r = [0u8; 8];
        rand::rng().fill_bytes(&mut r);
        std::env::temp_dir().join(format!(
            "adm-ipc-auth-{}-{}-{}",
            tag,
            std::process::id(),
            hex::encode(r)
        ))
    }

    #[cfg(unix)]
    #[test]
    fn token_file_created_with_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = unique_test_dir("perm");
        let path = dir.join("ipc_token");
        let token = load_or_create_token_at(&path).unwrap();
        assert_eq!(token.len(), 64);

        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "expected 0o600 permissions, got {mode:o}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_load_or_create_token_converges_on_single_token() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier};

        for round in 0..5 {
            let dir = unique_test_dir(&format!("race-{round}"));
            let path = Arc::new(dir.join("ipc_token"));
            let threads = 12;
            let barrier = Arc::new(Barrier::new(threads));

            let mut handles = Vec::with_capacity(threads);
            for _ in 0..threads {
                let p = Arc::clone(&path);
                let b = Arc::clone(&barrier);
                handles.push(std::thread::spawn(move || {
                    b.wait();
                    load_or_create_token_at(&p).unwrap()
                }));
            }

            let tokens: HashSet<String> = handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect();
            assert_eq!(
                tokens.len(),
                1,
                "concurrent callers diverged on round {round}: {tokens:?}"
            );
            let only = tokens.into_iter().next().unwrap();
            assert_eq!(only.len(), 64);
            assert_eq!(std::fs::read_to_string(&*path).unwrap().trim(), only);

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn replaces_corrupt_empty_token_file() {
        let dir = unique_test_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ipc_token");
        std::fs::write(&path, "").unwrap();

        let token = load_or_create_token_at(&path).unwrap();
        assert_eq!(token.len(), 64);
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), token);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
