use adm_ipc::{
    AuthStatus, Envelope, MessageBody, PublishAccountAuthEvent, PublishAccountDto,
    PublishAdapterKind, PublishPlatform, StartPublishAccountLoginRequest,
};
use adm_platform::tools::platform_tool_limitation;
use adm_store::unix_now;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;

use super::ensure_account_dir;
use crate::manager::DownloadManager;

impl DownloadManager {
    pub(crate) async fn handle_start_publish_account_login(
        &self,
        req: StartPublishAccountLoginRequest,
    ) -> MessageBody {
        let Ok(Some(mut acc)) = self.store.get_publish_account(&req.account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{}'", req.account_id),
            };
        };

        let session_id = format!("qr_{}", Uuid::new_v4().simple());
        let valid_pair = matches!(
            (acc.platform, req.adapter),
            (PublishPlatform::Bilibili, PublishAdapterKind::Biliup)
                | (PublishPlatform::Bilibili, PublishAdapterKind::BilibiliCli)
                | (PublishPlatform::Douyin, PublishAdapterKind::DouyinOpenCli)
        );
        if !valid_pair {
            return MessageBody::Error {
                code: "adapter_platform_mismatch".into(),
                message: format!(
                    "adapter '{}' does not match platform '{}'",
                    req.adapter.as_str(),
                    acc.platform.as_str()
                ),
            };
        }

        let (os, arch) = self.current_os_arch();
        if req.adapter == PublishAdapterKind::DouyinOpenCli {
            if let Some(note) = platform_tool_limitation("douyin_open_cli", &os, &arch) {
                acc.douyin_cli_auth_status = AuthStatus::Unsupported;
                acc.updated_at = unix_now();
                let _ = self.store.upsert_publish_account(&acc);
                let ev = PublishAccountAuthEvent {
                    session_id,
                    account_id: acc.id.clone(),
                    adapter: req.adapter,
                    state: "unsupported".into(),
                    qr_image_path: None,
                    qr_text: None,
                    message: note,
                    account: Some(acc),
                };
                self.broadcast_auth_event(&ev);
                return MessageBody::PublishAccountAuthUpdate(ev);
            }
        }

        let data_dir = self.current_data_dir();
        let acc_dir = match ensure_account_dir(&data_dir, &acc) {
            Ok(d) => d,
            Err(e) => {
                return MessageBody::Error {
                    code: "account_dir_failed".into(),
                    message: e,
                };
            }
        };

        let login_key = format!("{}:{}", acc.id, req.adapter.as_str());
        {
            let mut active = self.publish_state.active_login_keys.lock().unwrap();
            if !active.insert(login_key.clone()) {
                return MessageBody::Error {
                    code: "login_already_in_progress".into(),
                    message: format!(
                        "QR login is already in progress for account '{}' ({})",
                        acc.id,
                        req.adapter.as_str()
                    ),
                };
            }
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.publish_state
            .active_login_cancels
            .lock()
            .unwrap()
            .insert(session_id.clone(), cancel.clone());

        let event = match req.adapter {
            PublishAdapterKind::Biliup => {
                self.login_biliup(&session_id, &mut acc, &acc_dir, cancel)
                    .await
            }
            PublishAdapterKind::BilibiliCli => {
                self.login_bilibili_cli(&session_id, &mut acc, &acc_dir, cancel)
                    .await
            }
            PublishAdapterKind::DouyinOpenCli => {
                self.login_douyin_cli(&session_id, &mut acc, &acc_dir, cancel)
                    .await
            }
            PublishAdapterKind::DouyinManualHandoff => unreachable!(),
        };

        self.publish_state
            .active_login_cancels
            .lock()
            .unwrap()
            .remove(&session_id);
        self.publish_state
            .active_login_keys
            .lock()
            .unwrap()
            .remove(&login_key);
        acc.last_checked_at = Some(unix_now());
        acc.updated_at = unix_now();
        let _ = self.store.upsert_publish_account(&acc);

        let mut final_ev = event;
        final_ev.account = Some(acc);
        self.broadcast_auth_event(&final_ev);
        MessageBody::PublishAccountAuthUpdate(final_ev)
    }

    pub(crate) fn handle_cancel_publish_account_login(&self, session_id: &str) -> MessageBody {
        let found = {
            let guard = self.publish_state.active_login_cancels.lock().unwrap();
            if let Some(flag) = guard.get(session_id) {
                flag.store(true, Ordering::SeqCst);
                true
            } else {
                false
            }
        };
        MessageBody::Ack {
            ok: found,
            message: Some(if found {
                "login session cancelled".into()
            } else {
                "login session not found".into()
            }),
        }
    }

    pub(crate) async fn refresh_account_adapters(&self, acc: &mut PublishAccountDto) {
        let data_dir = self.current_data_dir();
        let Ok(acc_dir) = ensure_account_dir(&data_dir, acc) else {
            return;
        };
        match acc.platform {
            PublishPlatform::Bilibili => self.refresh_bilibili_account(acc, &acc_dir).await,
            PublishPlatform::Douyin => self.refresh_douyin_account(acc, &acc_dir).await,
        }
    }

    pub(crate) fn broadcast_auth_event(&self, ev: &PublishAccountAuthEvent) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PublishAccountAuthUpdate(ev.clone()),
        ));
    }
}

pub(crate) fn auth_state_event(
    session_id: &str,
    account_id: &str,
    adapter: PublishAdapterKind,
    state: &str,
    message: &str,
) -> PublishAccountAuthEvent {
    PublishAccountAuthEvent {
        session_id: session_id.to_string(),
        account_id: account_id.to_string(),
        adapter,
        state: state.to_string(),
        qr_image_path: None,
        qr_text: None,
        message: message.to_string(),
        account: None,
    }
}

pub(crate) fn auth_error_event(
    session_id: &str,
    account_id: &str,
    adapter: PublishAdapterKind,
    message: &str,
) -> PublishAccountAuthEvent {
    auth_state_event(session_id, account_id, adapter, "error", message)
}
