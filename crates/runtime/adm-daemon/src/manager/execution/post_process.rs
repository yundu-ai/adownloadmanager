use adm_core::{compute_file_checksum, verify_file_checksum, ChecksumAlgorithm};
use adm_ipc::{MessageBody, TaskCompletionAction};
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tracing::{info, warn};

use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::DownloadManager;

/// Split a command template into `(program, args)` respecting single/double quotes and backslash escapes,
/// then expand `{file}`, `{dir}`, `{category}`, and case-insensitive IDM `[File]` *after* tokenization
/// so filenames containing spaces or shell metacharacters (`;`, `&`, `$()`, backticks) are never
/// interpreted by a shell.
pub fn expand_post_process_command(
    template: &str,
    file: &Path,
    dir: &Path,
    category: &str,
) -> Result<(String, Vec<String>), String> {
    let raw_tokens = split_command_tokens(template)?;
    if raw_tokens.is_empty() {
        return Err("post-process command template is empty".into());
    }
    let file_str = file.display().to_string();
    let dir_str = dir.display().to_string();
    let expand = |tok: String| -> String {
        let with_braces = tok
            .replace("{file}", &file_str)
            .replace("{dir}", &dir_str)
            .replace("{category}", category);
        replace_ascii_case_insensitive(&with_braces, "[file]", &file_str)
    };
    let mut iter = raw_tokens.into_iter().map(expand);
    let program = iter.next().unwrap();
    let args: Vec<String> = iter.collect();
    Ok((program, args))
}

fn replace_ascii_case_insensitive(input: &str, needle: &str, replacement: &str) -> String {
    let lower_in = input.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    if !lower_in.contains(&lower_needle) {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while let Some(idx) = lower_in[pos..].find(&lower_needle) {
        let abs = pos + idx;
        out.push_str(&input[pos..abs]);
        out.push_str(replacement);
        pos = abs + needle.len();
    }
    out.push_str(&input[pos..]);
    out
}

pub fn expand_queue_completion_command(
    template: &str,
    queue_id: &str,
    queue_name: &str,
) -> Result<(String, Vec<String>), String> {
    let raw_tokens = split_command_tokens(template)?;
    if raw_tokens.is_empty() {
        return Err("queue completion command template is empty".into());
    }
    let mut iter = raw_tokens.into_iter().map(|tok| {
        tok.replace("{queue_id}", queue_id)
            .replace("{queue}", queue_name)
    });
    let program = iter.next().unwrap();
    let args: Vec<String> = iter.collect();
    Ok((program, args))
}

pub(crate) fn split_command_tokens(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' && q == '"' {
                if let Some(&next) = chars.peek() {
                    if matches!(next, '"' | '\\') {
                        cur.push(chars.next().unwrap());
                    } else {
                        cur.push(c);
                    }
                } else {
                    cur.push(c);
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            in_token = true;
        } else if c.is_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut cur));
                in_token = false;
            }
        } else {
            cur.push(c);
            in_token = true;
        }
    }
    if quote.is_some() {
        return Err("unterminated quote in post-process command template".into());
    }
    if in_token {
        tokens.push(cur);
    }
    Ok(tokens)
}

pub(crate) struct CompletedTaskHook {
    pub task_id: String,
    pub filename: String,
    pub category: String,
    pub output_path: PathBuf,
    pub completion_action: TaskCompletionAction,
    pub expected_checksum: Option<String>,
}

impl DownloadManager {
    pub async fn verify_task_checksum(
        &self,
        task_id: &str,
        expected_override: Option<String>,
        algorithm_override: Option<String>,
    ) -> Result<MessageBody, String> {
        let (path, stored_expected) = {
            let guard = self.tasks.read().await;
            let entry = guard
                .get(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;
            (
                PathBuf::from(&entry.status.output_path),
                entry.status.expected_checksum.clone(),
            )
        };

        if !path.exists() {
            return Err(format!("file does not exist on disk: {}", path.display()));
        }

        let effective_expected = expected_override
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or(stored_expected);

        let (algo_str, actual, expected_clean, status) = if let Some(spec) = effective_expected {
            let spec_clone = spec.clone();
            let path_clone = path.clone();
            let verified = tokio::task::spawn_blocking(move || {
                verify_file_checksum(&path_clone, &spec_clone)
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

            match verified {
                Some(v) => {
                    let st = if v.matched { "verified" } else { "mismatch" };
                    (
                        v.algorithm.as_str().to_string(),
                        v.actual,
                        Some(format!("{}:{}", v.algorithm.as_str(), v.expected)),
                        st.to_string(),
                    )
                }
                None => {
                    let algo = algorithm_override
                        .as_deref()
                        .and_then(ChecksumAlgorithm::parse_name)
                        .unwrap_or(ChecksumAlgorithm::Sha256);
                    let path_clone = path.clone();
                    let actual = tokio::task::spawn_blocking(move || {
                        compute_file_checksum(&path_clone, algo)
                    })
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())?;
                    (
                        algo.as_str().to_string(),
                        actual,
                        Some(spec),
                        "invalid_spec".to_string(),
                    )
                }
            }
        } else {
            let algo = algorithm_override
                .as_deref()
                .and_then(ChecksumAlgorithm::parse_name)
                .unwrap_or(ChecksumAlgorithm::Sha256);
            let path_clone = path.clone();
            let actual =
                tokio::task::spawn_blocking(move || compute_file_checksum(&path_clone, algo))
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())?;
            (
                algo.as_str().to_string(),
                actual,
                None,
                "computed".to_string(),
            )
        };

        let (dto, stored) = {
            let mut guard = self.tasks.write().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| format!("task '{task_id}' not found"))?;
            if expected_clean.is_some() {
                entry.status.expected_checksum = expected_clean.clone();
            }
            entry.status.actual_checksum = Some(format!("{algo_str}:{actual}"));
            entry.status.checksum_status = Some(status.clone());
            (entry.status.clone(), entry_to_stored_task(entry))
        };
        let _ = self.store.upsert_task(&stored);
        self.broadcast_task_progress(&dto);

        Ok(MessageBody::ChecksumResult {
            task_id: task_id.to_string(),
            algorithm: algo_str,
            actual,
            expected: expected_clean,
            status,
        })
    }

    /// Execute post-completion hook pipeline for a completed download:
    /// 1. Auto-verify checksum if `expected_checksum` was configured.
    /// 2. Trigger OS completion notification (if enabled in settings).
    /// 3. Run per-task OpenFile / RevealInFolder action (if selected).
    /// 4. Asynchronously execute custom post-processing command template (if enabled).
    pub(crate) async fn handle_task_completed_hooks(&self, hook: CompletedTaskHook) {
        let CompletedTaskHook {
            task_id,
            filename,
            category,
            output_path,
            completion_action,
            expected_checksum,
        } = hook;
        if let Some(spec) = expected_checksum.filter(|s| !s.trim().is_empty()) {
            let _ = self.verify_task_checksum(&task_id, Some(spec), None).await;
        }

        let settings = self.settings().await;
        if settings.notifications_enabled {
            let title = "ADM — Download Complete";
            let body = format!("{filename} ({category})");
            // When adm-desktop is connected, it owns per-event `sound_events` playback, so keep
            // the OS notification silent to prevent double-chime and honor disabling task_complete.
            let play_os_sound = self.gui_client_count() == 0
                && settings.notification_sound
                && settings.sound_events.task_complete.enabled;
            if let Err(e) = self.platform.notify_completion(
                title,
                &body,
                play_os_sound,
                Some(&output_path),
            ) {
                warn!(task_id = %task_id, error = %e, "completion notification failed");
            }
        }

        self.run_task_completion_action(&task_id, completion_action, &output_path)
            .await;

        self.maybe_broadcast_publish_draft_prompt(&task_id, &output_path)
            .await;

        let (task_url, task_total_bytes) = {
            let guard = self.tasks.read().await;
            guard
                .get(&task_id)
                .map(|e| (e.status.url.clone(), e.status.total_bytes.or(Some(e.status.downloaded_bytes))))
                .unwrap_or_else(|| (String::new(), None))
        };
        if !task_url.is_empty() {
            self.spawn_after_download_plugins(
                task_id.clone(),
                task_url,
                filename.clone(),
                output_path.clone(),
                category.clone(),
                task_total_bytes,
            );
        }

        if settings.post_process_enabled && !settings.post_process_command.trim().is_empty() {
            let mgr = self.clone();
            let template = settings.post_process_command.clone();
            tokio::spawn(async move {
                mgr.run_post_process_command(&task_id, &template, &output_path, &category)
                    .await;
            });
        }
    }

    async fn run_post_process_command(
        &self,
        task_id: &str,
        template: &str,
        output_path: &Path,
        category: &str,
    ) {
        let dir = output_path.parent().unwrap_or_else(|| Path::new("."));
        let result_str = match expand_post_process_command(template, output_path, dir, category) {
            Ok((program, args)) => {
                info!(task_id, %program, argc = args.len(), "running post-process command");
                let mut cmd = Command::new(&program);
                cmd.args(&args);
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x0800_0000);
                }
                match cmd.output().await {
                    Ok(out) => {
                        let code = out.status.code().unwrap_or(-1);
                        if out.status.success() {
                            format!("ok (exit {code})")
                        } else {
                            let err_snip = String::from_utf8_lossy(&out.stderr);
                            let err_snip = err_snip.trim();
                            if err_snip.is_empty() {
                                format!("failed (exit {code})")
                            } else {
                                let preview: String = err_snip.chars().take(160).collect();
                                format!("failed (exit {code}): {preview}")
                            }
                        }
                    }
                    Err(e) => format!("failed: {e}"),
                }
            }
            Err(e) => format!("failed: {e}"),
        };

        let updated = {
            let mut guard = self.tasks.write().await;
            guard.get_mut(task_id).map(|entry| {
                entry.status.post_process_result = Some(result_str.clone());
                (entry.status.clone(), entry_to_stored_task(entry))
            })
        };
        if let Some((dto, stored)) = updated {
            let _ = self.store.upsert_task(&stored);
            self.broadcast_task_progress(&dto);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_core::parse_expected_checksum;

    #[test]
    fn expands_post_process_placeholders_without_shell_injection() {
        let file = Path::new("/tmp/downloads/evil;rm -rf ~.zip");
        let dir = Path::new("/tmp/downloads");
        let (prog, args) = expand_post_process_command(
            r#""/usr/local/bin/my scanner" --file {file} --dir={dir} --cat "{category}""#,
            file,
            dir,
            "Compressed",
        )
        .unwrap();
        assert_eq!(prog, "/usr/local/bin/my scanner");
        assert_eq!(
            args,
            vec![
                "--file",
                "/tmp/downloads/evil;rm -rf ~.zip",
                "--dir=/tmp/downloads",
                "--cat",
                "Compressed",
            ]
        );
    }

    #[test]
    fn parse_expected_checksum_helper_accepts_all_three_algos() {
        assert!(parse_expected_checksum("md5:900150983cd24fb0d6963f7d28e17f72").is_some());
        assert!(parse_expected_checksum("sha1:a9993e364706816aba3e25717850c26c9cd0d89d").is_some());
        assert!(parse_expected_checksum(
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        )
        .is_some());
    }

    #[test]
    fn expands_queue_completion_command_without_shell_injection() {
        let (prog, args) = expand_queue_completion_command(
            r#""/usr/bin/notify" --id {queue_id} --name "{queue}""#,
            "q_night",
            "Night;rm -rf /",
        )
        .unwrap();
        assert_eq!(prog, "/usr/bin/notify");
        assert_eq!(args, vec!["--id", "q_night", "--name", "Night;rm -rf /"]);
    }

    #[test]
    fn expands_idm_file_placeholder_case_insensitively_without_shell_injection() {
        let file = Path::new("/tmp/downloads/中文 & $(whoami);echo.exe");
        let dir = Path::new("/tmp/downloads");
        let (prog, args) = expand_post_process_command(
            r#""C:\Program Files\Windows Defender\MpCmdRun.exe" -Scan -ScanType 3 -File "[File]" --alt=[file] --upper=[FILE] --cat={category}"#,
            file,
            dir,
            "Programs",
        )
        .unwrap();
        assert_eq!(prog, r"C:\Program Files\Windows Defender\MpCmdRun.exe");
        assert_eq!(
            args,
            vec![
                "-Scan",
                "-ScanType",
                "3",
                "-File",
                "/tmp/downloads/中文 & $(whoami);echo.exe",
                "--alt=/tmp/downloads/中文 & $(whoami);echo.exe",
                "--upper=/tmp/downloads/中文 & $(whoami);echo.exe",
                "--cat=Programs",
            ]
        );
    }
}
