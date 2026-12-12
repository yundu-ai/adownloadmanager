use adm_ipc::{
    ExternalToolKindDto, MessageBody, PublishContentKind, PublishPlatform, PublishTaskDto,
    PublishTaskStatus,
};
use adm_platform::tools::ToolInvocation;
use adm_store::unix_now;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use super::auth_bilibili::bili_cli_isolated_env;
use super::{biliup_cookie_path, ensure_account_dir, redact_cli_output};
use crate::manager::DownloadManager;

impl DownloadManager {
    pub(crate) async fn run_bilibili_publish_task(
        &self,
        mut task: PublishTaskDto,
        cancel: Arc<AtomicBool>,
    ) {
        let task_id_key = task.id.clone();
        let finish_cleanup = || {
            self.publish_state
                .active_task_cancels
                .lock()
                .unwrap()
                .remove(&task_id_key);
        };

        let Ok(Some(acc)) = self.store.get_publish_account(&task.account_id) else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some(format!("Publish Account '{}' not found", task.account_id));
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
            finish_cleanup();
            return;
        };
        let data_dir = self.current_data_dir();
        let Ok(acc_dir) = ensure_account_dir(&data_dir, &acc) else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("failed to access isolated account directory".into());
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
            finish_cleanup();
            return;
        };

        task.status = PublishTaskStatus::Uploading;
        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);

        match task.content_kind {
            PublishContentKind::Video => {
                self.execute_biliup_upload(&mut task, &acc_dir, cancel)
                    .await;
            }
            PublishContentKind::TextDynamic => {
                self.execute_bilibili_text_dynamic(&mut task, &acc_dir, cancel)
                    .await;
            }
        }

        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);
        finish_cleanup();
    }

    async fn execute_biliup_upload(
        &self,
        task: &mut PublishTaskDto,
        acc_dir: &std::path::Path,
        cancel: Arc<AtomicBool>,
    ) {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::Biliup)
            .await
        else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("biliup is not installed".into());
            return;
        };
        let cookie_file = biliup_cookie_path(acc_dir);
        let mut args = vec![
            "-u".into(),
            cookie_file.display().to_string(),
            "upload".into(),
            "--title".into(),
            task.title.clone(),
        ];

        if let Some(ref bili) = task.metadata.bilibili {
            if bili.tid > 0 {
                args.push("--tid".into());
                args.push(bili.tid.to_string());
            }
            if !bili.tags.is_empty() {
                args.push("--tag".into());
                args.push(bili.tags.join(","));
            }
            if !bili.description.trim().is_empty() {
                args.push("--desc".into());
                args.push(bili.description.clone());
            }
            let copyright = if bili.copyright == 2 { 2 } else { 1 };
            args.push("--copyright".into());
            args.push(copyright.to_string());
            if copyright == 2 {
                if let Some(ref src) = bili.source_url.as_deref().filter(|s| !s.trim().is_empty()) {
                    args.push("--source".into());
                    args.push((*src).to_string());
                }
            }
            if let Some(dtime) = bili.dtime {
                args.push("--dtime".into());
                args.push(dtime.to_string());
            }
            if let Some(ref line) = bili.upload_line.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("--line".into());
                args.push((*line).to_string());
            }
            if let Some(ref dyn_txt) =
                bili.dynamic_text.as_deref().filter(|s| !s.trim().is_empty())
            {
                args.push("--dynamic".into());
                args.push((*dyn_txt).to_string());
            }
        }
        if let Some(ref cover) = task.cover_path.as_deref().filter(|s| !s.trim().is_empty()) {
            args.push("--cover".into());
            args.push((*cover).to_string());
        }
        for file in &task.media_files {
            args.push(file.clone());
        }

        let inv = ToolInvocation {
            program: bin,
            args,
            env: HashMap::new(),
            working_dir: Some(acc_dir.to_path_buf()),
            timeout_ms: 0,
        };

        let progress_lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let lines_acc = progress_lines.clone();
        let mgr_prog = self.clone();
        let task_snapshot = Arc::new(Mutex::new(task.clone()));
        let snap_cb = task_snapshot.clone();
        let runner = self.current_tool_runner();

        let res = tokio::task::spawn_blocking(move || {
            let cb = move |line: &str| {
                {
                    let mut logs = lines_acc.lock().unwrap();
                    logs.push(redact_cli_output(line));
                    if logs.len() > 40 {
                        logs.remove(0);
                    }
                }
                if let Some(pct) = extract_progress_percent(line) {
                    let mut st = snap_cb.lock().unwrap();
                    if pct > st.progress_percent {
                        st.progress_percent = pct;
                        st.logs_tail = lines_acc.lock().unwrap().join("\n");
                        mgr_prog.broadcast_publish_task(&st);
                    }
                }
            };
            runner.run(&inv, Some(&cancel), Some(&cb))
        })
        .await;

        let tail = progress_lines.lock().unwrap().join("\n");
        task.logs_tail = tail;
        match res {
            Ok(Ok(out)) if out.cancelled => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some("upload cancelled".into());
            }
            Ok(Ok(out)) if out.exit_code == 0 => {
                task.status = PublishTaskStatus::Published;
                task.progress_percent = 100;
                task.uploaded_bytes = task.total_bytes.unwrap_or(0);
                task.published_at = Some(unix_now());
                if let Some(bvid) = extract_bvid(&out.stdout).or_else(|| extract_bvid(&out.stderr)) {
                    task.remote_url = Some(format!("https://www.bilibili.com/video/{bvid}"));
                    task.remote_id = Some(bvid);
                }
            }
            Ok(Ok(out)) => {
                task.status = PublishTaskStatus::Failed;
                let msg = redact_cli_output(out.stderr.trim());
                task.error_message = Some(if msg.is_empty() {
                    format!("biliup exited with code {}", out.exit_code)
                } else {
                    msg
                });
            }
            Ok(Err(e)) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
            Err(e) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
        }
    }

    async fn execute_bilibili_text_dynamic(
        &self,
        task: &mut PublishTaskDto,
        acc_dir: &std::path::Path,
        cancel: Arc<AtomicBool>,
    ) {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
        else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("bilibili-cli is not installed".into());
            return;
        };
        let text = task
            .metadata
            .text_dynamic
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(task.title.as_str())
            .to_string();
        let inv = ToolInvocation {
            program: bin,
            args: vec!["dynamic-post".into(), text, "--json".into()],
            env: bili_cli_isolated_env(acc_dir),
            working_dir: None,
            timeout_ms: 30_000,
        };
        let runner = self.current_tool_runner();
        match tokio::task::spawn_blocking(move || runner.run(&inv, Some(&cancel), None)).await {
            Ok(Ok(out)) if out.exit_code == 0 => {
                task.status = PublishTaskStatus::Published;
                task.progress_percent = 100;
                task.published_at = Some(unix_now());
                task.logs_tail = redact_cli_output(out.stdout.trim());
                if let Ok(v) = serde_json::from_str::<Value>(out.stdout.trim()) {
                    if let Some(did) = v
                        .pointer("/data/dynamic_id")
                        .or_else(|| v.pointer("/data/id"))
                        .and_then(|x| x.as_str().map(String::from).or_else(|| x.as_i64().map(|n| n.to_string())))
                    {
                        task.remote_url = Some(format!("https://t.bilibili.com/{did}"));
                        task.remote_id = Some(did);
                    }
                }
            }
            Ok(Ok(out)) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(format!(
                    "bilibili-cli dynamic-post failed ({}): {}",
                    out.exit_code,
                    redact_cli_output(out.stderr.trim())
                ));
            }
            Ok(Err(e)) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
            Err(e) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
        }
    }

    pub(crate) async fn handle_delete_bilibili_dynamic(
        &self,
        account_id: &str,
        dynamic_id: &str,
    ) -> MessageBody {
        let Ok(Some(acc)) = self.store.get_publish_account(account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{account_id}'"),
            };
        };
        if acc.platform != PublishPlatform::Bilibili {
            return MessageBody::Error {
                code: "adapter_platform_mismatch".into(),
                message: "DeleteBilibiliDynamic requires a Bilibili Publish Account".into(),
            };
        }
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
        else {
            return MessageBody::Error {
                code: "tool_not_installed".into(),
                message: "bilibili-cli is not installed".into(),
            };
        };
        let data_dir = self.current_data_dir();
        let Ok(acc_dir) = ensure_account_dir(&data_dir, &acc) else {
            return MessageBody::Error {
                code: "account_dir_failed".into(),
                message: "failed to access account dir".into(),
            };
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "dynamic-delete".into(),
                dynamic_id.trim().to_string(),
                "--json".into(),
            ],
            env: bili_cli_isolated_env(&acc_dir),
            working_dir: None,
            timeout_ms: 20_000,
        };
        let runner = self.current_tool_runner();
        match tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await {
            Ok(Ok(out)) if out.exit_code == 0 => MessageBody::Ack {
                ok: true,
                message: Some("dynamic deleted".into()),
            },
            Ok(Ok(out)) => MessageBody::Error {
                code: "bilibili_dynamic_delete_failed".into(),
                message: format!(
                    "bili dynamic-delete exited {}: {}",
                    out.exit_code,
                    redact_cli_output(out.stderr.trim())
                ),
            },
            Ok(Err(e)) => MessageBody::Error {
                code: "bilibili_dynamic_delete_failed".into(),
                message: e.to_string(),
            },
            Err(e) => MessageBody::Error {
                code: "bilibili_dynamic_delete_failed".into(),
                message: e.to_string(),
            },
        }
    }
}

fn extract_progress_percent(line: &str) -> Option<u8> {
    let pct_idx = line.find('%')?;
    let prefix = &line[..pct_idx];
    let num_str: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let val: f64 = num_str.parse().ok()?;
    Some(val.round().clamp(0.0, 100.0) as u8)
}

fn extract_bvid(text: &str) -> Option<String> {
    for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.starts_with("BV") && token.len() >= 10 {
            return Some(token.to_string());
        }
    }
    None
}
