use adm_core::{compute_file_checksum, ChecksumAlgorithm};
use adm_ipc::{
    Envelope, ExternalToolKindDto, ExternalToolProgressEvent, InstallExternalToolRequest,
    MessageBody,
};
use adm_platform::tools::{
    managed_tool_binary_path, managed_tools_dir, platform_tool_limitation,
    set_executable_permissions, tool_binary_stem, ToolInvocation,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::manager::DownloadManager;

impl DownloadManager {
    pub(crate) async fn handle_install_external_tool(
        &self,
        req: InstallExternalToolRequest,
    ) -> MessageBody {
        if !req.tool.supports_managed_install() {
            return MessageBody::Error {
                code: "tool_not_managed".into(),
                message: "bilibili-cli requires Python >= 3.10; install via `uv tool install bilibili-cli` or `pipx install bilibili-cli`".into(),
            };
        }

        let (os, arch) = self.current_os_arch();
        if let Some(note) = platform_tool_limitation(req.tool.as_key(), &os, &arch) {
            return MessageBody::Error {
                code: "tool_platform_unsupported".into(),
                message: note,
            };
        }

        let data_dir = self.effective_tools_root_data_dir().await;
        if !req.force && managed_tool_binary_path(&data_dir, req.tool.as_key()).is_file() {
            return MessageBody::ExternalToolsList {
                tools: self.list_external_tools().await,
            };
        }

        let (download_url, fetched_sha) = match req
            .download_url_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(u) => (u.to_string(), None),
            None => match self.resolve_default_release(req.tool, &os, &arch).await {
                Ok((u, sha)) => (u, sha),
                Err(msg) => {
                    return MessageBody::Error {
                        code: "tool_release_unavailable".into(),
                        message: msg,
                    };
                }
            },
        };

        let Some(expected_sha) = req
            .expected_sha256_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .or(fetched_sha)
        else {
            return MessageBody::Error {
                code: "tool_checksum_missing".into(),
                message: format!(
                    "SHA256 digest unavailable for {} release; refusing unverified installation",
                    req.tool.as_key()
                ),
            };
        };

        let staging_dir = managed_tools_dir(&data_dir)
            .join(".staging")
            .join(Uuid::new_v4().to_string());
        if let Err(e) = std::fs::create_dir_all(&staging_dir) {
            return MessageBody::Error {
                code: "tool_install_io".into(),
                message: e.to_string(),
            };
        }

        let result = self
            .download_verify_and_install_tool(
                req.tool,
                &download_url,
                &expected_sha,
                &data_dir,
                &staging_dir,
            )
            .await;
        let _ = std::fs::remove_dir_all(&staging_dir);

        match result {
            Ok(()) => {
                self.broadcast_tool_progress(req.tool, "completed", 0, None, "installed");
                MessageBody::ExternalToolsList {
                    tools: self.list_external_tools().await,
                }
            }
            Err((code, message)) => {
                self.broadcast_tool_progress(req.tool, "failed", 0, None, &message);
                MessageBody::Error { code, message }
            }
        }
    }

    async fn download_verify_and_install_tool(
        &self,
        tool: ExternalToolKindDto,
        download_url: &str,
        expected_sha: &str,
        data_dir: &Path,
        staging_dir: &Path,
    ) -> Result<(), (String, String)> {
        self.broadcast_tool_progress(tool, "downloading", 0, None, "downloading release");
        let client = self.current_engine().await.client().clone();
        let resp = client
            .get(download_url)
            .send()
            .await
            .map_err(|e| ("tool_download_failed".into(), e.to_string()))?;
        if !resp.status().is_success() {
            return Err((
                "tool_download_failed".into(),
                format!("HTTP {}", resp.status().as_u16()),
            ));
        }

        let total = resp.content_length();
        let file_name = download_url
            .split('?')
            .next()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .unwrap_or(tool_binary_stem(tool.as_key()));
        let downloaded_path = staging_dir.join(file_name);

        let mut file = std::fs::File::create(&downloaded_path)
            .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
        let mut downloaded_bytes: u64 = 0;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| ("tool_download_failed".into(), e.to_string()))?;
            file.write_all(&bytes)
                .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
            downloaded_bytes += bytes.len() as u64;
        }
        drop(file);
        self.broadcast_tool_progress(tool, "verifying", downloaded_bytes, total, "verifying sha256");

        let actual_sha = {
            let p = downloaded_path.clone();
            tokio::task::spawn_blocking(move || compute_file_checksum(&p, ChecksumAlgorithm::Sha256))
                .await
                .map_err(|e| ("tool_verify_failed".into(), e.to_string()))?
                .map_err(|e| ("tool_verify_failed".into(), e.to_string()))?
        };

        if !actual_sha.eq_ignore_ascii_case(expected_sha) {
            return Err((
                "tool_checksum_mismatch".into(),
                format!("SHA256 mismatch: expected {expected_sha}, got {actual_sha}"),
            ));
        }

        self.broadcast_tool_progress(tool, "installing", downloaded_bytes, total, "installing binary");
        let extracted_bin = self
            .extract_if_archive(&downloaded_path, staging_dir, tool)
            .await?;
        let dest = managed_tool_binary_path(data_dir, tool.as_key());
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
        }
        let temp_dest = dest.with_extension("adm_new");
        std::fs::copy(&extracted_bin, &temp_dest)
            .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
        set_executable_permissions(&temp_dest)
            .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
        std::fs::rename(&temp_dest, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&temp_dest);
            ("tool_install_io".into(), e.to_string())
        })?;
        Ok(())
    }

    async fn extract_if_archive(
        &self,
        downloaded: &Path,
        staging_dir: &Path,
        tool: ExternalToolKindDto,
    ) -> Result<PathBuf, (String, String)> {
        let lower = downloaded
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_tar = lower.ends_with(".tar.gz")
            || lower.ends_with(".tgz")
            || lower.ends_with(".tar.xz");
        let is_zip = lower.ends_with(".zip");
        if !is_tar && !is_zip {
            return Ok(downloaded.to_path_buf());
        }

        let unpack_dir = staging_dir.join("unpacked");
        std::fs::create_dir_all(&unpack_dir)
            .map_err(|e| ("tool_install_io".into(), e.to_string()))?;
        let inv = ToolInvocation {
            program: PathBuf::from("tar"),
            args: vec![
                "-xf".into(),
                downloaded.display().to_string(),
                "-C".into(),
                unpack_dir.display().to_string(),
            ],
            env: HashMap::new(),
            working_dir: None,
            timeout_ms: 30_000,
        };
        let runner = self.current_tool_runner();
        let out = tokio::task::spawn_blocking(move || runner.run(&inv, None, None))
            .await
            .map_err(|e| ("tool_extract_failed".into(), e.to_string()))?
            .map_err(|e| ("tool_extract_failed".into(), e.to_string()))?;
        if out.exit_code != 0 {
            return Err((
                "tool_extract_failed".into(),
                format!("archive extraction failed: {}", out.stderr.trim()),
            ));
        }

        let expected_bin = adm_platform::exe_name(tool_binary_stem(tool.as_key()));
        find_binary_recursive(&unpack_dir, &expected_bin).ok_or_else(|| {
            (
                "tool_extract_failed".into(),
                format!("binary '{expected_bin}' not found inside archive"),
            )
        })
    }

    async fn resolve_default_release(
        &self,
        tool: ExternalToolKindDto,
        os: &str,
        arch: &str,
    ) -> Result<(String, Option<String>), String> {
        if tool == ExternalToolKindDto::DouyinOpenCli {
            let client = self.current_engine().await.client().clone();
            let resp = client
                .get("https://open.douyin.com/api/douyin/v1/cli/version/")
                .send()
                .await
                .map_err(|e| format!("failed to query douyin-open-cli version: {e}"))?;
            let body = resp
                .text()
                .await
                .map_err(|e| format!("failed to read douyin-open-cli version response: {e}"))?;
            let json: serde_json::Value = serde_json::from_str(&body)
                .map_err(|e| format!("invalid douyin-open-cli version json: {e}"))?;
            let version = json
                .get("data")
                .and_then(|d| d.get("version"))
                .or_else(|| json.get("version"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing douyin-open-cli latest version".to_string())?;
            let dy_os = match os {
                "macos" => "darwin",
                other => other,
            };
            let dy_arch = match arch {
                "aarch64" | "arm64" => "arm64",
                _ => "amd64",
            };
            let ext = if dy_os == "windows" { "zip" } else { "tar.gz" };
            let asset_name = format!("douyin-open-cli-{version}-{dy_os}-{dy_arch}.{ext}");
            let url = format!(
                "https://lf-aihub.douyinpic.com/obj/developer/douyin-open-cli/{asset_name}"
            );
            let sums_url = format!(
                "https://lf-aihub.douyinpic.com/obj/developer/douyin-open-cli/SHA256SUMS-{version}"
            );
            let sha = fetch_sha256_from_sums(&client, &sums_url, &asset_name).await;
            return Ok((url, sha));
        }
        if tool == ExternalToolKindDto::YtDlp {
            if let Some(url) = default_release_url(tool, os, arch) {
                let asset = url.rsplit('/').next().unwrap_or("");
                let client = self.current_engine().await.client().clone();
                let sha = fetch_sha256_from_sums(
                    &client,
                    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS",
                    asset,
                )
                .await;
                return Ok((url, sha));
            }
        }
        default_release_url(tool, os, arch)
            .map(|u| (u, None))
            .ok_or_else(|| format!("no managed release URL available for {} on {os}/{arch}", tool.as_key()))
    }

    fn broadcast_tool_progress(
        &self,
        tool: ExternalToolKindDto,
        stage: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        message: &str,
    ) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::ExternalToolProgress(ExternalToolProgressEvent {
                tool,
                stage: stage.to_string(),
                downloaded_bytes,
                total_bytes,
                message: message.to_string(),
            }),
        ));
    }
}

async fn fetch_sha256_from_sums(
    client: &reqwest::Client,
    sums_url: &str,
    asset_name: &str,
) -> Option<String> {
    let resp = client.get(sums_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && (name == asset_name || name.ends_with(&format!("/{asset_name}")))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn find_binary_recursive(dir: &Path, expected_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(expected_name))
            {
                return Some(path);
            }
        } else if path.is_dir() {
            if let Some(found) = find_binary_recursive(&path, expected_name) {
                return Some(found);
            }
        }
    }
    None
}

fn default_release_url(tool: ExternalToolKindDto, os: &str, arch: &str) -> Option<String> {
    match tool {
        ExternalToolKindDto::YtDlp => match (os, arch) {
            ("macos", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos".into())
            }
            ("windows", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe".into())
            }
            ("linux", "aarch64" | "arm64") => Some(
                "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
                    .into(),
            ),
            ("linux", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux".into())
            }
            _ => None,
        },
        ExternalToolKindDto::Biliup => match (os, arch) {
            ("macos", "aarch64" | "arm64") => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-aarch64-macos.tar.xz"
                    .into(),
            ),
            ("macos", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-macos.tar.xz"
                    .into(),
            ),
            ("linux", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-linux.tar.xz"
                    .into(),
            ),
            ("windows", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-windows.zip"
                    .into(),
            ),
            _ => None,
        },
        ExternalToolKindDto::DouyinOpenCli => None,
        ExternalToolKindDto::BilibiliCli => None,
    }
}
