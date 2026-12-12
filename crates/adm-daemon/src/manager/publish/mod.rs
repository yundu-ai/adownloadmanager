pub mod accounts;
pub mod adapters;
pub mod auth_bilibili;
pub mod auth_douyin;
pub mod bilibili_exec;
pub mod dispatch;
pub mod douyin_exec;
pub mod tasks;

use adm_ipc::{PublishAccountDto, REDACTED_SECRET};
use adm_platform::tools::set_owner_only_permissions;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// Runtime synchronization state for active QR login sessions and publish upload cancellations.
#[derive(Default)]
pub struct PublishRuntimeState {
    pub active_login_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub active_login_keys: Mutex<HashSet<String>>,
    pub active_task_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

/// Root directory for a specific Publish Account's isolated credential files (`<data_dir>/publish/accounts/<key>`).
pub fn account_credential_dir(data_dir: &Path, account: &PublishAccountDto) -> PathBuf {
    data_dir
        .join("publish")
        .join("accounts")
        .join(&account.credential_dir_key)
}

pub fn ensure_account_dir(data_dir: &Path, account: &PublishAccountDto) -> Result<PathBuf, String> {
    let dir = account_credential_dir(data_dir, account);
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create account dir: {e}"))?;
    let _ = set_owner_only_permissions(&dir, true);
    Ok(dir)
}

/// Recursively enforce owner-only permissions (`0700` directories, `0600` files) on an account credential tree.
pub fn enforce_owner_only_tree(root: &Path) {
    if !root.exists() {
        return;
    }
    if root.is_file() {
        let _ = set_owner_only_permissions(root, false);
        return;
    }
    let _ = set_owner_only_permissions(root, true);
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            enforce_owner_only_tree(&entry.path());
        }
    }
}

/// Redact cookie/token values from CLI stdout/stderr before persisting to SQLite or broadcasting over IPC (ADR-0009).
pub fn redact_cli_output(raw: &str) -> String {
    const SECRET_KEYS: &[&str] = &[
        "sessdata",
        "bili_jct",
        "access_token",
        "refresh_token",
        "client_secret",
        "authorization",
        "cookie",
        "ac_time_value",
    ];
    raw.lines()
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            if SECRET_KEYS.iter().any(|k| {
                lower.contains(&format!("{k}="))
                    || lower.contains(&format!("\"{k}\""))
                    || lower.contains(&format!("{k}:"))
            }) {
                format!("[REDACTED_LINE:{REDACTED_SECRET}]")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn biliup_cookie_path(account_dir: &Path) -> PathBuf {
    account_dir.join("biliup-cookies.json")
}

pub fn bili_cli_home_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("bili-home")
}

pub fn douyin_auth_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("douyin-auth")
}
