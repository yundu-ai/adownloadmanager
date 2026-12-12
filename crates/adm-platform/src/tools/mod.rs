pub mod fake_runner;
pub mod runner;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::os::PlatformError;
use crate::paths::exe_name;

pub use fake_runner::{FakeExternalToolRunner, FakeToolResponse};
pub use runner::RealExternalToolRunner;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPathSource {
    Custom,
    Managed,
    SystemPath,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInvocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub working_dir: Option<PathBuf>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub cancelled: bool,
}

pub type ToolLineCallback<'a> = &'a (dyn Fn(&str) + Send + Sync);

/// Shell-free parameterized subprocess execution seam for external CLI tools.
pub trait ExternalToolRunner: Send + Sync {
    fn run(
        &self,
        invocation: &ToolInvocation,
        cancel: Option<&Arc<AtomicBool>>,
        on_line: Option<ToolLineCallback<'_>>,
    ) -> Result<ToolOutput, PlatformError>;
}

pub fn tool_binary_stem(tool: &str) -> &'static str {
    match tool {
        "biliup" => "biliup",
        "douyin_open_cli" | "douyin-open-cli" => "douyin-open-cli",
        "yt_dlp" | "yt-dlp" => "yt-dlp",
        "bilibili_cli" | "bilibili-cli" | "bili" => "bili",
        _ => "tool",
    }
}

pub fn managed_tools_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("tools")
}

pub fn managed_tool_binary_path(data_dir: &Path, tool: &str) -> PathBuf {
    let dir_name = tool.replace('-', "_");
    let bin = exe_name(tool_binary_stem(tool));
    managed_tools_dir(data_dir).join(dir_name).join(bin)
}

/// Discover an external CLI binary with strict precedence:
/// 1. Explicit user custom path
/// 2. Managed tool directory (`<data_dir>/tools/<tool>/<bin>`)
/// 3. System `PATH`
pub fn resolve_tool_binary(
    tool: &str,
    custom_path: Option<&str>,
    data_dir: &Path,
    path_env: Option<&OsStr>,
) -> Option<(PathBuf, ToolPathSource)> {
    if let Some(raw) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some((p, ToolPathSource::Custom));
        }
    }

    let managed = managed_tool_binary_path(data_dir, tool);
    if managed.is_file() {
        return Some((managed, ToolPathSource::Managed));
    }

    let bin_name = exe_name(tool_binary_stem(tool));
    let owned_env;
    let search_path = match path_env {
        Some(v) => v,
        None => {
            owned_env = std::env::var_os("PATH")?;
            owned_env.as_os_str()
        }
    };
    for dir in std::env::split_paths(search_path) {
        let candidate = dir.join(&bin_name);
        if candidate.is_file() {
            return Some((candidate, ToolPathSource::SystemPath));
        }
    }
    None
}

/// Surface known upstream OS/architecture platform constraints for external tools.
pub fn platform_tool_limitation(tool: &str, target_os: &str, target_arch: &str) -> Option<String> {
    let normalized_tool = tool.replace('-', "_");
    let os = target_os.to_ascii_lowercase();
    let arch = target_arch.to_ascii_lowercase();
    if normalized_tool == "douyin_open_cli"
        && os == "linux"
        && matches!(arch.as_str(), "aarch64" | "arm64")
    {
        return Some(
            "douyin-open-cli PC device SDK is currently unavailable on Linux arm64; Douyin manual handoff remains available.".into(),
        );
    }
    None
}

/// Enforce owner-only filesystem permissions (`0700` dirs / `0600` files on Unix) for credential isolation.
pub fn set_owner_only_permissions(path: &Path, is_dir: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_dir { 0o700 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    {
        let _ = (path, is_dir);
    }
    Ok(())
}

/// Mark a downloaded managed tool binary executable (`0755` on Unix).
pub fn set_executable_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
