use adm_ipc::{
    AuthStatus, DouyinVideoListResult, ExternalToolKindDto, ListDouyinVideosRequest, MessageBody,
    PublishAccountAuthEvent, PublishAccountDto, PublishAdapterKind, PublishPlatform,
};
use adm_platform::tools::{
    platform_tool_limitation, set_owner_only_permissions, ToolInvocation,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::adapters::{auth_error_event, auth_state_event};
use super::{douyin_auth_dir, enforce_owner_only_tree, ensure_account_dir, redact_cli_output};
use crate::manager::DownloadManager;

pub(crate) fn douyin_cli_isolated_env(account_dir: &Path) -> HashMap<String, String> {
    let auth_dir = douyin_auth_dir(account_dir);
    let _ = std::fs::create_dir_all(&auth_dir);
    let _ = set_owner_only_permissions(&auth_dir, true);
    HashMap::from([(
        "DOUYIN_OPEN_CLI_AUTH_DIR".into(),
        auth_dir.display().to_string(),
    )])
}

impl DownloadManager {
    pub(crate) async fn refresh_douyin_account(&self, acc: &mut PublishAccountDto, acc_dir: &Path) {
        let (os, arch) = self.current_os_arch();
        if platform_tool_limitation("douyin_open_cli", &os, &arch).is_some() {
            acc.douyin_cli_auth_status = AuthStatus::Unsupported;
            return;
        }
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            return;
        };
        let runner = self.current_tool_runner();
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "auth".into(),
                "status".into(),
                "--output".into(),
                "json".into(),
            ],
            env: douyin_cli_isolated_env(acc_dir),
            working_dir: None,
            timeout_ms: 15_000,
        };
        if let Ok(Ok(out)) = tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await
        {
            if out.exit_code == 0 {
                if let Ok(v) = serde_json::from_str::<Value>(out.stdout.trim()) {
                    let authed = v
                        .get("authenticated")
                        .or_else(|| v.pointer("/data/authenticated"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    acc.douyin_cli_auth_status = if authed {
                        AuthStatus::Authenticated
                    } else {
                        AuthStatus::Expired
                    };
                    if let Some(oid) = v
                        .get("open_id")
                        .or_else(|| v.pointer("/data/open_id"))
                        .and_then(Value::as_str)
                    {
                        acc.remote_uid = Some(oid.to_string());
                    }
                    if let Some(nick) = v
                        .get("nickname")
                        .or_else(|| v.pointer("/data/nickname"))
                        .and_then(Value::as_str)
                    {
                        acc.remote_nickname = Some(nick.to_string());
                    }
                    if let Some(exp) = v
                        .get("expires_at")
                        .or_else(|| v.pointer("/data/expires_at"))
                        .and_then(Value::as_i64)
                    {
                        acc.expires_at = Some(exp);
                    }
                }
            } else {
                acc.douyin_cli_auth_status = AuthStatus::Unauthenticated;
            }
        }
    }

    pub(crate) async fn login_douyin_cli(
        &self,
        session_id: &str,
        acc: &mut PublishAccountDto,
        acc_dir: &Path,
        cancel: Arc<AtomicBool>,
    ) -> PublishAccountAuthEvent {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            return auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                "douyin-open-cli is not installed",
            );
        };
        let env = douyin_cli_isolated_env(acc_dir);
        let auth_dir_str = douyin_auth_dir(acc_dir).display().to_string();

        let begin_inv = ToolInvocation {
            program: bin.clone(),
            args: vec![
                "auth".into(),
                "login".into(),
                "--begin".into(),
                "--key-dir".into(),
                auth_dir_str.clone(),
                "--output".into(),
                "json".into(),
            ],
            env: env.clone(),
            working_dir: None,
            timeout_ms: 20_000,
        };
        let runner1 = self.current_tool_runner();
        let c1 = cancel.clone();
        let begin_out =
            match tokio::task::spawn_blocking(move || runner1.run(&begin_inv, Some(&c1), None))
                .await
            {
                Ok(Ok(o)) if o.exit_code == 0 => o,
                Ok(Ok(o)) => {
                    return auth_error_event(
                        session_id,
                        &acc.id,
                        PublishAdapterKind::DouyinOpenCli,
                        &format!(
                            "douyin auth --begin failed: {}",
                            redact_cli_output(o.stderr.trim())
                        ),
                    );
                }
                Ok(Err(e)) => {
                    return auth_error_event(
                        session_id,
                        &acc.id,
                        PublishAdapterKind::DouyinOpenCli,
                        &e.to_string(),
                    );
                }
                Err(e) => {
                    return auth_error_event(
                        session_id,
                        &acc.id,
                        PublishAdapterKind::DouyinOpenCli,
                        &e.to_string(),
                    );
                }
            };

        let begin_json: Value = serde_json::from_str(begin_out.stdout.trim()).unwrap_or(Value::Null);
        let qr_image_path = begin_json
            .get("qr_image_path")
            .or_else(|| begin_json.pointer("/data/qr_image_path"))
            .and_then(Value::as_str)
            .map(String::from);
        let qr_ev = PublishAccountAuthEvent {
            session_id: session_id.to_string(),
            account_id: acc.id.clone(),
            adapter: PublishAdapterKind::DouyinOpenCli,
            state: "qr_ready".into(),
            qr_image_path,
            qr_text: None,
            message: "scan QR code with Douyin app".into(),
            account: None,
        };
        self.broadcast_auth_event(&qr_ev);

        let complete_inv = ToolInvocation {
            program: bin,
            args: vec![
                "auth".into(),
                "login".into(),
                "--complete".into(),
                "--key-dir".into(),
                auth_dir_str,
                "--output".into(),
                "json".into(),
            ],
            env,
            working_dir: None,
            timeout_ms: 120_000,
        };
        let runner2 = self.current_tool_runner();
        match tokio::task::spawn_blocking(move || runner2.run(&complete_inv, Some(&cancel), None))
            .await
        {
            Ok(Ok(out)) if out.cancelled => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                "cancelled",
                "login cancelled",
            ),
            Ok(Ok(out)) if out.timed_out => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                "timeout",
                "QR login timed out",
            ),
            Ok(Ok(out)) if out.exit_code == 0 => {
                enforce_owner_only_tree(&douyin_auth_dir(acc_dir));
                acc.douyin_cli_auth_status = AuthStatus::Authenticated;
                self.refresh_douyin_account(acc, acc_dir).await;
                auth_state_event(
                    session_id,
                    &acc.id,
                    PublishAdapterKind::DouyinOpenCli,
                    "authenticated",
                    "douyin-open-cli authenticated",
                )
            }
            Ok(Ok(out)) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                &format!(
                    "douyin auth --complete failed: {}",
                    redact_cli_output(out.stderr.trim())
                ),
            ),
            Ok(Err(e)) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                &e.to_string(),
            ),
            Err(e) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::DouyinOpenCli,
                &e.to_string(),
            ),
        }
    }

    pub(crate) async fn logout_douyin_cli(&self, acc_dir: &Path) -> Result<(), String> {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            return Ok(());
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec!["auth".into(), "logout".into()],
            env: douyin_cli_isolated_env(acc_dir),
            working_dir: None,
            timeout_ms: 10_000,
        };
        let runner = self.current_tool_runner();
        let _ = tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await;
        Ok(())
    }

    pub(crate) async fn handle_list_douyin_videos(
        &self,
        req: ListDouyinVideosRequest,
    ) -> MessageBody {
        let Ok(Some(acc)) = self.store.get_publish_account(&req.account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{}'", req.account_id),
            };
        };
        if acc.platform != PublishPlatform::Douyin {
            return MessageBody::Error {
                code: "adapter_platform_mismatch".into(),
                message: "ListDouyinPublishedVideos requires a Douyin Publish Account".into(),
            };
        }
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            return MessageBody::Error {
                code: "tool_not_installed".into(),
                message: "douyin-open-cli is not installed".into(),
            };
        };
        let data_dir = self.current_data_dir();
        let Ok(acc_dir) = ensure_account_dir(&data_dir, &acc) else {
            return MessageBody::Error {
                code: "account_dir_failed".into(),
                message: "failed to access account credential dir".into(),
            };
        };
        let count = req.count.unwrap_or(10).clamp(1, 30);
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "video".into(),
                "list".into(),
                "--count".into(),
                count.to_string(),
                "--output".into(),
                "json".into(),
            ],
            env: douyin_cli_isolated_env(&acc_dir),
            working_dir: None,
            timeout_ms: 20_000,
        };
        let runner = self.current_tool_runner();
        match tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await {
            Ok(Ok(out)) if out.exit_code == 0 => {
                let parsed: Value = serde_json::from_str(out.stdout.trim()).unwrap_or(Value::Null);
                let items = parsed
                    .pointer("/data/list")
                    .or_else(|| parsed.get("list"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                MessageBody::DouyinPublishedVideosResult(DouyinVideoListResult {
                    account_id: acc.id,
                    items,
                })
            }
            Ok(Ok(out)) => MessageBody::Error {
                code: "douyin_video_list_failed".into(),
                message: format!(
                    "douyin-open-cli exited {}: {}",
                    out.exit_code,
                    redact_cli_output(out.stderr.trim())
                ),
            },
            Ok(Err(e)) => MessageBody::Error {
                code: "douyin_video_list_failed".into(),
                message: e.to_string(),
            },
            Err(e) => MessageBody::Error {
                code: "douyin_video_list_failed".into(),
                message: e.to_string(),
            },
        }
    }
}
