use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adm_platform::tools::{ExternalToolRunner, ToolInvocation};

use crate::permissions::PermissionGuard;
use crate::{PluginError, Result};

const MAX_HTTP_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginHttpRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginHttpResponse {
    pub status: u16,
    pub final_url: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginProcessOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Capability-gated host bridge shared by both `boa_engine` JS and `wasmtime` WIT runtimes.
#[derive(Clone)]
pub struct PluginHostBridge {
    pub settings: Value,
    pub guard: PermissionGuard,
    pub tool_runner: Option<Arc<dyn ExternalToolRunner>>,
    pub logs: Arc<Mutex<Vec<String>>>,
}

impl PluginHostBridge {
    pub fn new(
        settings: Value,
        guard: PermissionGuard,
        tool_runner: Option<Arc<dyn ExternalToolRunner>>,
    ) -> Self {
        Self {
            settings,
            guard,
            tool_runner,
            logs: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn settings_json(&self) -> String {
        serde_json::to_string(&self.settings).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn log(&self, level: &str, message: &str) {
        let entry = format!("[{}:{}] {}", self.guard.plugin_id, level, message);
        tracing::debug!("{entry}");
        if let Ok(mut logs) = self.logs.lock() {
            if logs.len() < 64 {
                logs.push(entry);
            }
        }
    }

    /// Execute a permission-checked HTTP request with redirect-target domain re-validation
    /// (prevents SSRF bypasses via 30x redirects to disallowed hosts).
    pub fn http_request(&self, req: &PluginHttpRequest) -> Result<PluginHttpResponse> {
        let initial_url = self.guard.check_network_url(&req.url)?;
        let timeout_ms = req.timeout_ms.unwrap_or(5_000).clamp(100, 15_000);

        let guard = self.guard.clone();
        let method = req.method.to_ascii_uppercase();
        let headers = req.headers.clone();
        let body = req.body.clone();

        // Execute on an isolated OS thread with a dedicated current-thread Tokio runtime so
        // synchronous JS/Wasm host callbacks never deadlock a multi-threaded Tokio executor.
        let handle = std::thread::spawn(move || -> Result<PluginHttpResponse> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| PluginError::Runtime(format!("http runtime init failed: {e}")))?;

            rt.block_on(async move {
                let redirect_denied: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
                let redirect_denied_cb = Arc::clone(&redirect_denied);
                let redirect_guard = guard.clone();
                let policy = reqwest::redirect::Policy::custom(move |attempt| {
                    if attempt.previous().len() >= 5 {
                        return attempt.error("too many redirects");
                    }
                    match redirect_guard.check_network_url(attempt.url().as_str()) {
                        Ok(_) => attempt.follow(),
                        Err(e) => {
                            if let Ok(mut slot) = redirect_denied_cb.lock() {
                                *slot = Some(e.to_string());
                            }
                            attempt.error(e)
                        }
                    }
                });

                let client = reqwest::Client::builder()
                    .redirect(policy)
                    .timeout(Duration::from_millis(timeout_ms))
                    .build()
                    .map_err(|e| PluginError::Runtime(format!("http client build failed: {e}")))?;

                let parsed_method = reqwest::Method::from_bytes(method.as_bytes())
                    .map_err(|e| PluginError::Runtime(format!("invalid HTTP method: {e}")))?;

                let mut builder = client.request(parsed_method, initial_url);
                for (k, v) in &headers {
                    builder = builder.header(k, v);
                }
                if let Some(b) = body {
                    builder = builder.body(b);
                }

                let mut resp = builder.send().await.map_err(|e| {
                    if let Ok(mut slot) = redirect_denied.lock() {
                        if let Some(denied_msg) = slot.take() {
                            return PluginError::PermissionDenied(denied_msg);
                        }
                    }
                    let msg = e.to_string();
                    if msg.contains("not permitted") || msg.contains("disallowed URL scheme") {
                        PluginError::PermissionDenied(msg)
                    } else {
                        PluginError::Runtime(format!("http request failed: {msg}"))
                    }
                })?;

                let final_url = resp.url().to_string();
                guard.check_network_url(&final_url)?;
                let status = resp.status().as_u16();
                let mut resp_headers = HashMap::new();
                for (k, v) in resp.headers() {
                    if let Ok(val) = v.to_str() {
                        resp_headers.insert(k.as_str().to_string(), val.to_string());
                    }
                }
                // Stream chunks into a bounded buffer so oversized responses cannot OOM the host.
                let mut buf = Vec::new();
                while let Some(chunk) = resp
                    .chunk()
                    .await
                    .map_err(|e| PluginError::Runtime(format!("http read failed: {e}")))?
                {
                    let remaining = MAX_HTTP_RESPONSE_BYTES.saturating_sub(buf.len());
                    if remaining == 0 {
                        break;
                    }
                    let take = chunk.len().min(remaining);
                    buf.extend_from_slice(&chunk[..take]);
                    if buf.len() >= MAX_HTTP_RESPONSE_BYTES {
                        break;
                    }
                }
                let body_text = String::from_utf8_lossy(&buf).to_string();
                Ok(PluginHttpResponse {
                    status,
                    final_url,
                    headers: resp_headers,
                    body: body_text,
                })
            })
        });

        handle
            .join()
            .map_err(|_| PluginError::Runtime("http worker thread panicked".to_string()))?
    }

    pub fn fs_read_text(&self, path: &str) -> Result<String> {
        let resolved = self.guard.resolve_allowed_fs_path(path, false)?;
        let meta = std::fs::metadata(&resolved)?;
        if meta.len() > 2 * 1024 * 1024 {
            return Err(PluginError::Runtime(
                "file exceeds 2 MiB plugin read limit".to_string(),
            ));
        }
        Ok(std::fs::read_to_string(resolved)?)
    }

    pub fn fs_write_text(&self, path: &str, content: &str) -> Result<()> {
        if content.len() > 2 * 1024 * 1024 {
            return Err(PluginError::Runtime(
                "content exceeds 2 MiB plugin write limit".to_string(),
            ));
        }
        let resolved = self.guard.resolve_allowed_fs_path(path, true)?;
        std::fs::write(resolved, content)?;
        Ok(())
    }

    pub fn run_process(&self, program: &str, args: &[String]) -> Result<PluginProcessOutput> {
        self.guard.check_process_program(program)?;
        let Some(runner) = &self.tool_runner else {
            return Err(PluginError::Runtime(
                "external tool runner is not configured".to_string(),
            ));
        };
        let _ = std::fs::create_dir_all(&self.guard.plugin_data_dir);
        let invocation = ToolInvocation {
            program: std::path::PathBuf::from(program),
            args: args.to_vec(),
            env: HashMap::new(),
            working_dir: Some(self.guard.plugin_data_dir.clone()),
            timeout_ms: 10_000,
        };
        let output = runner
            .run(&invocation, None, None)
            .map_err(|e| PluginError::Runtime(format!("process execution failed: {e}")))?;
        Ok(PluginProcessOutput {
            exit_code: output.exit_code,
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_ipc::{PluginNetworkPermissionDto, PluginPermissionsDto};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn http_request_streams_and_caps_oversized_response_at_2_mib() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let total_size = MAX_HTTP_RESPONSE_BYTES * 2;

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {total_size}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(header.as_bytes());
            let chunk = vec![b'A'; 64 * 1024];
            let mut sent = 0usize;
            while sent < total_size {
                let n = (total_size - sent).min(chunk.len());
                if stream.write_all(&chunk[..n]).is_err() {
                    break;
                }
                sent += n;
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let guard = PermissionGuard {
            plugin_id: "community.http-cap".to_string(),
            granted: PluginPermissionsDto {
                network: Some(PluginNetworkPermissionDto {
                    domains: vec!["127.0.0.1".to_string()],
                }),
                ..Default::default()
            },
            data_root: tmp.path().to_path_buf(),
            plugin_data_dir: tmp.path().join("plugin_data"),
            allowed_artifact_dirs: Vec::new(),
        };
        let bridge = PluginHostBridge::new(Value::Object(Default::default()), guard, None);
        let resp = bridge
            .http_request(&PluginHttpRequest {
                method: "GET".to_string(),
                url: format!("http://{addr}/big"),
                headers: HashMap::new(),
                body: None,
                timeout_ms: Some(5_000),
            })
            .unwrap();

        assert_eq!(resp.status, 200);
        assert_eq!(resp.body.len(), MAX_HTTP_RESPONSE_BYTES);
        assert!(resp.body.bytes().all(|b| b == b'A'));

        let _ = server.join();
    }
}
