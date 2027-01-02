use adm_ipc::{
    PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto,
    PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
    PluginTransferExecuteRequestDto, PluginTransferExecuteResponseDto, PluginTransferProgressDto,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::runtime::HookKind;
use crate::{PluginError, Result};

#[path = "sidecar_codec.rs"]
mod codec;

pub use codec::{read_frame, write_frame, MAX_FRAME_BYTES};

const POLL_INTERVAL: Duration = Duration::from_millis(20);
const CANCEL_GRACE_PERIOD: Duration = Duration::from_millis(500);
const SHUTDOWN_GRACE_PERIOD: Duration = Duration::from_millis(50);

const BASE_ENV_ALLOWLIST: &[&str] = &[
    "PATH", "HOME", "USERPROFILE", "TMPDIR", "TEMP", "SYSTEMROOT", "LANG",
];

const SENSITIVE_ENV_FRAGMENTS: &[&str] = &[
    "SECRET", "TOKEN", "PASSWORD", "PASSWD", "PRIVATE_KEY", "API_KEY",
    "ACCESS_KEY", "CREDENTIAL", "COOKIE", "SESSION", "AUTH",
];

const SENSITIVE_ENV_PREFIXES: &[&str] = &[
    "AWS_", "GCP_", "GOOGLE_APPLICATION_", "AZURE_", "SSH_", "GITHUB_",
    "OPENAI_", "ANTHROPIC_", "LD_", "DYLD_", "PYTHONSTARTUP", "NODE_OPTIONS",
];

/// Launch specification for an out-of-process JSON-RPC 2.0 over stdio sidecar plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub env_allowlist: Vec<String>,
}

/// Returns true if an environment variable key is considered sensitive or unsafe to inherit.
pub fn is_sensitive_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if SENSITIVE_ENV_PREFIXES
        .iter()
        .any(|prefix| upper.starts_with(prefix))
    {
        return true;
    }
    SENSITIVE_ENV_FRAGMENTS
        .iter()
        .any(|frag| upper.contains(frag))
}

/// Build the sanitized environment variable list for a sidecar child process.
///
/// Only variables in the minimal safe base allowlist (`PATH`, `HOME`, `USERPROFILE`, `TMPDIR`,
/// `TEMP`, `SYSTEMROOT`, `LANG`) and non-sensitive keys explicitly listed in `allowlist` are
/// inherited from the host environment.
pub fn build_sanitized_env(allowlist: &[String]) -> Vec<(String, String)> {
    build_sanitized_env_from(std::env::vars(), allowlist)
}

pub(crate) fn build_sanitized_env_from<I>(
    host_env: I,
    allowlist: &[String],
) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (String, String)>,
{
    let base: HashSet<String> = BASE_ENV_ALLOWLIST
        .iter()
        .map(|k| k.to_ascii_uppercase())
        .collect();
    let mut allowed: HashSet<String> = base.clone();

    for key in allowlist {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if !base.contains(&upper) && is_sensitive_env_key(trimmed) {
            tracing::warn!(
                env_key = trimmed,
                "blocked sensitive environment variable from sidecar allowlist"
            );
            continue;
        }
        allowed.insert(upper);
    }

    host_env
        .into_iter()
        .filter(|(k, _)| allowed.contains(&k.to_ascii_uppercase()))
        .collect()
}

struct SidecarSession {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Result<Option<Value>>>,
    next_id: u64,
}

impl SidecarSession {
    fn spawn(spec: &SidecarSpec) -> Result<Self> {
        if spec.command.trim().is_empty() {
            return Err(PluginError::InvalidPackage(
                "sidecar command must not be empty".to_string(),
            ));
        }

        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_clear()
            .envs(build_sanitized_env(&spec.env_allowlist));

        if let Some(dir) = &spec.working_dir {
            cmd.current_dir(dir);
        }

        let mut child = cmd.spawn().map_err(|err| {
            PluginError::Runtime(format!(
                "failed to spawn sidecar process '{}': {err}",
                spec.command
            ))
        })?;

        let stdin = child.stdin.take().ok_or_else(|| {
            PluginError::Runtime("failed to capture sidecar stdin pipe".to_string())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            PluginError::Runtime("failed to capture sidecar stdout pipe".to_string())
        })?;
        let stderr = child.stderr.take();

        if let Some(stderr_pipe) = stderr {
            let command_name = spec.command.clone();
            let _ = std::thread::Builder::new()
                .name("adm-sidecar-stderr".to_string())
                .spawn(move || drain_stderr(stderr_pipe, &command_name));
        }

        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("adm-sidecar-stdout".to_string())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    match read_frame(&mut reader) {
                        Ok(Some(val)) => {
                            if tx.send(Ok(Some(val))).is_err() {
                                break;
                            }
                        }
                        Ok(None) => {
                            let _ = tx.send(Ok(None));
                            break;
                        }
                        Err(err) => {
                            let _ = tx.send(Err(err));
                            break;
                        }
                    }
                }
            })
            .map_err(|err| {
                PluginError::Runtime(format!("failed to spawn sidecar stdout reader: {err}"))
            })?;

        Ok(Self {
            child,
            stdin: Some(stdin),
            rx,
            next_id: 1,
        })
    }

    fn send_request(&mut self, method: &str, params: Value) -> Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let stdin = self.stdin.as_mut().ok_or_else(|| {
            PluginError::Runtime("sidecar stdin is already closed".to_string())
        })?;
        write_frame(stdin, &payload)?;
        Ok(id)
    }

    fn send_cancel_notification(&mut self, request_id: u64) {
        if let Some(stdin) = self.stdin.as_mut() {
            let payload = json!({
                "jsonrpc": "2.0",
                "method": "$/cancelRequest",
                "params": { "id": request_id },
            });
            let _ = write_frame(stdin, &payload);
        }
    }

    fn initialize(&mut self, deadline: Instant, timeout_ms: u64) -> Result<()> {
        let id = self.send_request(
            "initialize",
            json!({
                "protocolVersion": "1.0",
                "clientInfo": {
                    "name": "adm-plugin",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        )?;
        let _ = self.await_response(id, deadline, timeout_ms, None, |_, _| {})?;
        Ok(())
    }

    fn await_response<F>(
        &mut self,
        expected_id: u64,
        deadline: Instant,
        timeout_ms: u64,
        cancel_flag: Option<&Arc<AtomicBool>>,
        mut on_notification: F,
    ) -> Result<Value>
    where
        F: FnMut(&str, &Value),
    {
        let mut cancel_sent_at: Option<Instant> = None;

        loop {
            let now = Instant::now();
            if now >= deadline {
                self.force_kill();
                return Err(PluginError::Timeout(timeout_ms));
            }

            if let Some(flag) = cancel_flag {
                if flag.load(Ordering::Relaxed) {
                    if let Some(sent_at) = cancel_sent_at {
                        if now.duration_since(sent_at) >= CANCEL_GRACE_PERIOD {
                            self.force_kill();
                            return Err(PluginError::Runtime(
                                "sidecar request cancelled".to_string(),
                            ));
                        }
                    } else {
                        self.send_cancel_notification(expected_id);
                        cancel_sent_at = Some(now);
                    }
                }
            }

            let mut wait = deadline.saturating_duration_since(now).min(POLL_INTERVAL);
            if let Some(sent_at) = cancel_sent_at {
                let grace_left = CANCEL_GRACE_PERIOD.saturating_sub(now.duration_since(sent_at));
                wait = wait.min(grace_left.max(Duration::from_millis(1)));
            }

            match self.rx.recv_timeout(wait) {
                Ok(Ok(Some(frame))) => {
                    if let Some(id_val) = frame.get("id") {
                        if id_val.as_u64() == Some(expected_id) {
                            return extract_rpc_result(frame);
                        }
                        continue;
                    }
                    if let Some(method) = frame.get("method").and_then(Value::as_str) {
                        let params = frame.get("params").unwrap_or(&Value::Null);
                        on_notification(method, params);
                    }
                }
                Ok(Ok(None)) => {
                    if cancel_sent_at.is_some() {
                        return Err(PluginError::Runtime(
                            "sidecar request cancelled".to_string(),
                        ));
                    }
                    return Err(PluginError::Runtime(
                        "sidecar process exited before returning a JSON-RPC response".to_string(),
                    ));
                }
                Ok(Err(err)) => {
                    self.force_kill();
                    return Err(err);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if cancel_sent_at.is_some() {
                        return Err(PluginError::Runtime(
                            "sidecar request cancelled".to_string(),
                        ));
                    }
                    return Err(PluginError::Runtime(
                        "sidecar stdout reader channel disconnected unexpectedly".to_string(),
                    ));
                }
            }
        }
    }

    fn force_kill(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn finish(mut self) {
        self.stdin.take();
        let start = Instant::now();
        while start.elapsed() < SHUTDOWN_GRACE_PERIOD {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for SidecarSession {
    fn drop(&mut self) {
        self.stdin.take();
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn drain_stderr<R: Read>(mut stderr: R, command: &str) {
    let mut buf = [0u8; 2048];
    let mut logged_bytes = 0usize;
    while let Ok(n) = stderr.read(&mut buf) {
        if n == 0 {
            break;
        }
        if logged_bytes < 8192 {
            let snippet = String::from_utf8_lossy(&buf[..n]);
            tracing::debug!(sidecar = command, stderr = %snippet.trim(), "sidecar stderr output");
            logged_bytes += n;
        }
    }
}

fn extract_rpc_result(frame: Value) -> Result<Value> {
    if let Some(err) = frame.get("error").filter(|v| !v.is_null()) {
        let code = err.get("code").and_then(Value::as_i64).unwrap_or(-32000);
        let message = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown sidecar RPC error");
        return Err(PluginError::Runtime(format!(
            "sidecar RPC error ({code}): {message}"
        )));
    }
    Ok(frame.get("result").cloned().unwrap_or(Value::Null))
}

fn hook_method_name(hook: HookKind) -> &'static str {
    match hook {
        HookKind::CaptureEnrich => "hooks/capture_enrich",
        HookKind::ResolveUrl => "hooks/resolve_url",
        HookKind::BeforeDownload => "hooks/before_download",
        HookKind::AfterDownload => "hooks/after_download",
    }
}

fn parse_progress_notification(params: &Value) -> Option<PluginTransferProgressDto> {
    if let Ok(dto) = serde_json::from_value::<PluginTransferProgressDto>(params.clone()) {
        return Some(dto);
    }
    params
        .get("value")
        .and_then(|v| serde_json::from_value::<PluginTransferProgressDto>(v.clone()).ok())
}

fn invoke_unary_rpc(
    spec: &SidecarSpec,
    method: &str,
    params: Value,
    timeout_ms: u64,
) -> Result<Value> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let mut session = SidecarSession::spawn(spec)?;
    session.initialize(deadline, timeout_ms)?;
    let req_id = session.send_request(method, params)?;
    let result = session.await_response(req_id, deadline, timeout_ms, None, |_, _| {})?;
    session.finish();
    Ok(result)
}

/// Invoke a standard lifecycle hook (`hooks/<name>`) on a JSON-RPC 2.0 stdio sidecar plugin.
pub fn invoke_sidecar_hook(
    spec: &SidecarSpec,
    hook: HookKind,
    request: &Value,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    let result = invoke_unary_rpc(spec, hook_method_name(hook), request.clone(), timeout_ms)?;
    if result.is_null() {
        Ok(None)
    } else {
        Ok(Some(result))
    }
}

/// Probe whether a `transfer_executor` sidecar plugin can handle the given URL/request.
pub fn invoke_sidecar_transfer_can_handle(
    spec: &SidecarSpec,
    req: &PluginTransferCanHandleRequestDto,
    timeout_ms: u64,
) -> Result<PluginTransferCanHandleResponseDto> {
    let result = invoke_unary_rpc(
        spec,
        "transfer/canHandle",
        serde_json::to_value(req)?,
        timeout_ms,
    )?;
    Ok(serde_json::from_value(result)?)
}

/// Execute a managed transfer on a sidecar plugin with streaming `$/progress` callbacks and
/// cooperative `$/cancelRequest` + grace-period termination support.
pub fn invoke_sidecar_transfer_execute<F>(
    spec: &SidecarSpec,
    req: &PluginTransferExecuteRequestDto,
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
    timeout_ms: u64,
) -> Result<PluginTransferExecuteResponseDto>
where
    F: FnMut(PluginTransferProgressDto),
{
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let mut session = SidecarSession::spawn(spec)?;
    session.initialize(deadline, timeout_ms)?;
    let req_id = session.send_request("transfer/execute", serde_json::to_value(req)?)?;
    let result = session.await_response(
        req_id,
        deadline,
        timeout_ms,
        Some(&cancel_flag),
        |method, params| {
            if method == "$/progress" {
                if let Some(progress) = parse_progress_notification(params) {
                    on_progress(progress);
                }
            }
        },
    )?;
    session.finish();
    Ok(serde_json::from_value(result)?)
}

/// Fetch subtitle tracks via a `subtitle_provider` sidecar plugin.
pub fn invoke_sidecar_subtitle_fetch(
    spec: &SidecarSpec,
    req: &PluginSubtitleFetchRequestDto,
    timeout_ms: u64,
) -> Result<PluginSubtitleFetchResponseDto> {
    let result = invoke_unary_rpc(
        spec,
        "subtitle/fetch",
        serde_json::to_value(req)?,
        timeout_ms,
    )?;
    Ok(serde_json::from_value(result)?)
}

#[cfg(test)]
#[path = "sidecar_tests.rs"]
mod tests;
