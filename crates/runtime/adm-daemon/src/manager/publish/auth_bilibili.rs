use adm_ipc::{
    AuthStatus, ExternalToolKindDto, PublishAccountAuthEvent, PublishAccountDto, PublishAdapterKind,
};
use adm_platform::tools::{set_owner_only_permissions, ToolInvocation};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::adapters::{auth_error_event, auth_state_event};
use super::{
    bili_cli_home_dir, biliup_cookie_path, enforce_owner_only_tree, redact_cli_output,
};
use crate::manager::DownloadManager;

pub(crate) fn bili_cli_isolated_env(account_dir: &Path) -> HashMap<String, String> {
    let home = bili_cli_home_dir(account_dir);
    let _ = std::fs::create_dir_all(&home);
    let _ = set_owner_only_permissions(&home, true);
    let home_str = home.display().to_string();
    HashMap::from([
        ("HOME".into(), home_str.clone()),
        ("USERPROFILE".into(), home_str),
        ("OUTPUT".into(), "json".into()),
    ])
}

impl DownloadManager {
    pub(crate) async fn refresh_bilibili_account(
        &self,
        acc: &mut PublishAccountDto,
        acc_dir: &Path,
    ) {
        let cookie_file = biliup_cookie_path(acc_dir);
        if cookie_file.is_file() {
            if let Some((bin, _)) = self
                .resolve_external_tool(ExternalToolKindDto::Biliup)
                .await
            {
                let runner = self.current_tool_runner();
                let inv = ToolInvocation {
                    program: bin,
                    args: vec![
                        "-u".into(),
                        cookie_file.display().to_string(),
                        "renew".into(),
                    ],
                    env: HashMap::new(),
                    working_dir: None,
                    timeout_ms: 15_000,
                };
                if let Ok(Ok(out)) =
                    tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await
                {
                    acc.biliup_auth_status = if out.exit_code == 0 {
                        AuthStatus::Authenticated
                    } else {
                        AuthStatus::Expired
                    };
                }
            }
        } else {
            acc.biliup_auth_status = AuthStatus::Unauthenticated;
        }

        if let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
        {
            let runner = self.current_tool_runner();
            let inv = ToolInvocation {
                program: bin,
                args: vec!["whoami".into(), "--json".into()],
                env: bili_cli_isolated_env(acc_dir),
                working_dir: None,
                timeout_ms: 15_000,
            };
            if let Ok(Ok(out)) =
                tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await
            {
                if out.exit_code == 0 {
                    if let Ok(v) = serde_json::from_str::<Value>(out.stdout.trim()) {
                        if v.get("ok").and_then(Value::as_bool).unwrap_or(true) {
                            acc.bili_cli_auth_status = AuthStatus::Authenticated;
                            if let Some(uid) = v.pointer("/data/uid") {
                                acc.remote_uid = Some(uid.to_string().trim_matches('"').into());
                            }
                            if let Some(name) = v.pointer("/data/name").and_then(Value::as_str) {
                                acc.remote_nickname = Some(name.to_string());
                            }
                            if let Some(face) = v.pointer("/data/face").and_then(Value::as_str) {
                                acc.remote_avatar_url = Some(face.to_string());
                            }
                        }
                    }
                } else {
                    acc.bili_cli_auth_status = AuthStatus::Expired;
                }
            }
        }
    }

    pub(crate) async fn login_biliup(
        &self,
        session_id: &str,
        acc: &mut PublishAccountDto,
        acc_dir: &Path,
        cancel: Arc<AtomicBool>,
    ) -> PublishAccountAuthEvent {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::Biliup)
            .await
        else {
            return auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::Biliup,
                "biliup is not installed",
            );
        };
        let cookie_file = biliup_cookie_path(acc_dir);
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "-u".into(),
                cookie_file.display().to_string(),
                "login".into(),
            ],
            env: HashMap::new(),
            working_dir: Some(acc_dir.to_path_buf()),
            timeout_ms: 120_000,
        };
        let runner = self.current_tool_runner();
        let mgr_cb = self.clone();
        let sid_cb = session_id.to_string();
        let acc_cb = acc.id.clone();
        match tokio::task::spawn_blocking(move || {
            let qr_lines = std::sync::Mutex::new(Vec::<String>::new());
            let cb = move |line: &str| {
                if line.contains("http") || line.contains('█') || line.contains('▀') || line.contains('▄') {
                    let full_qr = {
                        let mut g = qr_lines.lock().unwrap();
                        g.push(redact_cli_output(line));
                        g.join("\n")
                    };
                    let ev = PublishAccountAuthEvent {
                        session_id: sid_cb.clone(),
                        account_id: acc_cb.clone(),
                        adapter: PublishAdapterKind::Biliup,
                        state: "qr_ready".into(),
                        qr_image_path: None,
                        qr_text: Some(full_qr),
                        message: "scan QR code with Bilibili app".into(),
                        account: None,
                    };
                    mgr_cb.broadcast_auth_event(&ev);
                }
            };
            runner.run(&inv, Some(&cancel), Some(&cb))
        })
        .await
        {
            Ok(Ok(out)) if out.cancelled => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::Biliup,
                "cancelled",
                "login cancelled",
            ),
            Ok(Ok(out)) if out.timed_out => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::Biliup,
                "timeout",
                "QR login timed out",
            ),
            Ok(Ok(out)) if out.exit_code == 0 => {
                if cookie_file.is_file() {
                    let _ = set_owner_only_permissions(&cookie_file, false);
                }
                acc.biliup_auth_status = AuthStatus::Authenticated;
                auth_state_event(
                    session_id,
                    &acc.id,
                    PublishAdapterKind::Biliup,
                    "authenticated",
                    "biliup authenticated",
                )
            }
            Ok(Ok(out)) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::Biliup,
                &format!("biliup login failed: {}", redact_cli_output(out.stderr.trim())),
            ),
            Ok(Err(e)) => {
                auth_error_event(session_id, &acc.id, PublishAdapterKind::Biliup, &e.to_string())
            }
            Err(e) => {
                auth_error_event(session_id, &acc.id, PublishAdapterKind::Biliup, &e.to_string())
            }
        }
    }

    pub(crate) async fn login_bilibili_cli(
        &self,
        session_id: &str,
        acc: &mut PublishAccountDto,
        acc_dir: &Path,
        cancel: Arc<AtomicBool>,
    ) -> PublishAccountAuthEvent {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
        else {
            return auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                "bilibili-cli is not installed",
            );
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec!["login".into()],
            env: bili_cli_isolated_env(acc_dir),
            working_dir: None,
            timeout_ms: 120_000,
        };
        let runner = self.current_tool_runner();
        let mgr_cb = self.clone();
        let sid_cb = session_id.to_string();
        let acc_cb = acc.id.clone();
        match tokio::task::spawn_blocking(move || {
            let qr_lines = std::sync::Mutex::new(Vec::<String>::new());
            let cb = move |line: &str| {
                if line.contains('█') || line.contains('▀') || line.contains('▄') || line.contains("已扫码") {
                    let full_qr = {
                        let mut g = qr_lines.lock().unwrap();
                        if !line.contains("已扫码") {
                            g.push(redact_cli_output(line));
                        }
                        if g.is_empty() { None } else { Some(g.join("\n")) }
                    };
                    let ev = PublishAccountAuthEvent {
                        session_id: sid_cb.clone(),
                        account_id: acc_cb.clone(),
                        adapter: PublishAdapterKind::BilibiliCli,
                        state: if line.contains("已扫码") { "polling" } else { "qr_ready" }.into(),
                        qr_image_path: None,
                        qr_text: full_qr,
                        message: "scan QR code with Bilibili app".into(),
                        account: None,
                    };
                    mgr_cb.broadcast_auth_event(&ev);
                }
            };
            runner.run(&inv, Some(&cancel), Some(&cb))
        })
        .await
        {
            Ok(Ok(out)) if out.cancelled => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                "cancelled",
                "login cancelled",
            ),
            Ok(Ok(out)) if out.timed_out => auth_state_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                "timeout",
                "QR login timed out",
            ),
            Ok(Ok(out)) if out.exit_code == 0 => {
                enforce_owner_only_tree(&bili_cli_home_dir(acc_dir));
                acc.bili_cli_auth_status = AuthStatus::Authenticated;
                self.refresh_bilibili_account(acc, acc_dir).await;
                auth_state_event(
                    session_id,
                    &acc.id,
                    PublishAdapterKind::BilibiliCli,
                    "authenticated",
                    "bilibili-cli authenticated",
                )
            }
            Ok(Ok(out)) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                &format!("bili login failed: {}", redact_cli_output(out.stderr.trim())),
            ),
            Ok(Err(e)) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                &e.to_string(),
            ),
            Err(e) => auth_error_event(
                session_id,
                &acc.id,
                PublishAdapterKind::BilibiliCli,
                &e.to_string(),
            ),
        }
    }

    pub(crate) async fn logout_bilibili_cli(&self, acc_dir: &Path) -> Result<(), String> {
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
        else {
            return Ok(());
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec!["logout".into()],
            env: bili_cli_isolated_env(acc_dir),
            working_dir: None,
            timeout_ms: 10_000,
        };
        let runner = self.current_tool_runner();
        let _ = tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await;
        Ok(())
    }
}
