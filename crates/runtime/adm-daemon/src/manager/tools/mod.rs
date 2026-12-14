mod installer;
mod releases;

use adm_ipc::{
    ExternalToolKindDto, ExternalToolStatusDto, MessageBody, SetExternalToolPathRequest,
    ToolPathSourceDto,
};
use adm_platform::tools::{
    platform_tool_limitation, resolve_tool_binary, ExternalToolRunner, ToolInvocation,
    ToolPathSource,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::DownloadManager;

impl DownloadManager {
    /// Replace the external CLI runner (used by integration tests to inject `FakeExternalToolRunner`).
    pub fn set_tool_runner(&self, runner: Arc<dyn ExternalToolRunner>) {
        self.plugins.set_tool_runner(runner.clone());
        *self.tool_runner.write().unwrap() = runner;
    }

    pub fn current_tool_runner(&self) -> Arc<dyn ExternalToolRunner> {
        self.tool_runner.read().unwrap().clone()
    }

    /// Override the daemon's data directory for portable/isolated tool & account storage.
    pub fn set_data_dir(&self, dir: PathBuf) {
        self.plugins.set_data_dir(dir.clone());
        *self.data_dir.write().unwrap() = dir;
    }

    pub fn current_data_dir(&self) -> PathBuf {
        self.data_dir.read().unwrap().clone()
    }

    /// Override detected `(os, arch)` for deterministic cross-platform constraint testing.
    pub fn set_platform_target_override(&self, target: Option<(String, String)>) {
        *self.platform_target_override.lock().unwrap() = target;
    }

    pub(crate) fn current_os_arch(&self) -> (String, String) {
        if let Some((os, arch)) = self.platform_target_override.lock().unwrap().clone() {
            return (os, arch);
        }
        (
            std::env::consts::OS.to_string(),
            std::env::consts::ARCH.to_string(),
        )
    }

    pub(crate) async fn effective_tools_root_data_dir(&self) -> PathBuf {
        let cfg = self.settings().await;
        let custom = cfg.external_tools.managed_root_override.trim();
        if !custom.is_empty() {
            PathBuf::from(custom)
        } else {
            self.current_data_dir()
        }
    }

    pub(crate) async fn resolve_external_tool(
        &self,
        tool: ExternalToolKindDto,
    ) -> Option<(PathBuf, ToolPathSourceDto)> {
        let cfg = self.settings().await;
        let custom = cfg.external_tools.custom_paths.get(tool.as_key()).map(String::as_str);
        let data_dir = self.effective_tools_root_data_dir().await;
        resolve_tool_binary(tool.as_key(), custom, &data_dir, None).map(|(p, src)| {
            let dto_src = match src {
                ToolPathSource::Custom => ToolPathSourceDto::Custom,
                ToolPathSource::Managed => ToolPathSourceDto::Managed,
                ToolPathSource::SystemPath => ToolPathSourceDto::SystemPath,
                ToolPathSource::NotFound => ToolPathSourceDto::NotFound,
            };
            (p, dto_src)
        })
    }

    pub async fn list_external_tools(&self) -> Vec<ExternalToolStatusDto> {
        let (os, arch) = self.current_os_arch();
        let runner = self.current_tool_runner();
        let mut out = Vec::with_capacity(4);
        for tool in ExternalToolKindDto::all() {
            let resolved = self.resolve_external_tool(tool).await;
            let (installed, source, resolved_path, version) = match resolved {
                Some((path, src)) => {
                    let ver = probe_tool_version(&runner, &path).await;
                    (true, src, Some(path.display().to_string()), ver)
                }
                None => (false, ToolPathSourceDto::NotFound, None, None),
            };
            let platform_note = platform_tool_limitation(tool.as_key(), &os, &arch);
            let platform_supported = platform_note.is_none();
            let (install_hint, python_version) = if tool == ExternalToolKindDto::BilibiliCli {
                let py_ver = detect_python_version(&runner).await;
                let hint = if python_version_meets_310(py_ver.as_deref()) {
                    "uv tool install bilibili-cli  (或: pipx install bilibili-cli)".to_string()
                } else {
                    "需要 Python >= 3.10，安装后执行: uv tool install bilibili-cli".to_string()
                };
                (Some(hint), py_ver)
            } else {
                (None, None)
            };

            out.push(ExternalToolStatusDto {
                tool,
                display_name: tool.display_name().to_string(),
                installed,
                managed_install_supported: tool.supports_managed_install() && platform_supported,
                source,
                resolved_path,
                version,
                platform_supported,
                platform_note,
                install_hint,
                python_version,
            });
        }
        out
    }

    pub(crate) async fn handle_set_external_tool_path(
        &self,
        req: SetExternalToolPathRequest,
    ) -> MessageBody {
        let mut next = self.settings().await;
        let trimmed = req.custom_path.trim().to_string();
        if trimmed.is_empty() {
            next.external_tools.custom_paths.remove(req.tool.as_key());
        } else {
            next.external_tools
                .custom_paths
                .insert(req.tool.as_key().to_string(), trimmed);
        }
        if let Err(e) = self.apply_settings(next.clone()).await {
            return MessageBody::Error {
                code: "set_tool_path_failed".into(),
                message: e.to_string(),
            };
        }
        let resolved_proxy = self.resolved_proxy_label().await;
        let _ = self.events_tx.send(adm_ipc::Envelope::request(
            self.next_seq(),
            MessageBody::SettingsUpdated {
                settings: next.redacted(),
                resolved_proxy,
            },
        ));
        MessageBody::ExternalToolsList {
            tools: self.list_external_tools().await,
        }
    }
}

async fn probe_tool_version(runner: &Arc<dyn ExternalToolRunner>, bin: &Path) -> Option<String> {
    let runner = runner.clone();
    let inv = ToolInvocation {
        program: bin.to_path_buf(),
        args: vec!["--version".into()],
        env: HashMap::new(),
        working_dir: None,
        timeout_ms: 4_000,
    };
    tokio::task::spawn_blocking(move || runner.run(&inv, None, None))
        .await
        .ok()?
        .ok()
        .and_then(|out| {
            let line = out
                .stdout
                .lines()
                .chain(out.stderr.lines())
                .map(str::trim)
                .find(|l| !l.is_empty())?;
            Some(line.to_string())
        })
}

async fn detect_python_version(runner: &Arc<dyn ExternalToolRunner>) -> Option<String> {
    for bin in ["python3", "python"] {
        let runner = runner.clone();
        let inv = ToolInvocation {
            program: PathBuf::from(bin),
            args: vec!["--version".into()],
            env: HashMap::new(),
            working_dir: None,
            timeout_ms: 3_000,
        };
        if let Ok(Ok(out)) =
            tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await
        {
            if out.exit_code == 0 {
                if let Some(line) = out
                    .stdout
                    .lines()
                    .chain(out.stderr.lines())
                    .map(str::trim)
                    .find(|l| l.starts_with("Python "))
                {
                    return Some(line.to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn python_version_meets_310(raw: Option<&str>) -> bool {
    let Some(text) = raw else {
        return false;
    };
    let ver = text.trim().strip_prefix("Python ").unwrap_or(text.trim());
    let mut parts = ver.split('.');
    let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    major > 3 || (major == 3 && minor >= 10)
}
