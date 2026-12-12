use adm_ipc::{
    AuthStatus, CreatePublishAccountRequest, LogoutPublishAccountRequest, MessageBody,
    PublishAccountDto, PublishAdapterKind, PublishPlatform, RefreshPublishAccountRequest,
    UpdatePublishAccountRequest,
};
use adm_platform::tools::{platform_tool_limitation, set_owner_only_permissions};
use adm_store::unix_now;
use uuid::Uuid;

use super::{account_credential_dir, bili_cli_home_dir, biliup_cookie_path, douyin_auth_dir, ensure_account_dir};
use crate::manager::DownloadManager;

impl DownloadManager {
    pub fn list_publish_accounts(&self) -> Vec<PublishAccountDto> {
        self.store.list_publish_accounts().unwrap_or_default()
    }

    pub(crate) async fn handle_create_publish_account(
        &self,
        req: CreatePublishAccountRequest,
    ) -> MessageBody {
        let alias = req.alias.trim().to_string();
        if alias.is_empty() {
            return MessageBody::Error {
                code: "invalid_account_alias".into(),
                message: "account alias cannot be empty".into(),
            };
        }
        let existing = self.list_publish_accounts();
        let has_platform_account = existing.iter().any(|a| a.platform == req.platform);
        let id = format!("acc_{}", Uuid::new_v4().simple());
        let now = unix_now();
        let (os, arch) = self.current_os_arch();
        let douyin_status = if req.platform == PublishPlatform::Douyin
            && platform_tool_limitation("douyin_open_cli", &os, &arch).is_some()
        {
            AuthStatus::Unsupported
        } else {
            AuthStatus::Unauthenticated
        };

        let acc = PublishAccountDto {
            id: id.clone(),
            platform: req.platform,
            alias,
            is_default: req.set_default || !has_platform_account,
            credential_dir_key: id,
            biliup_auth_status: AuthStatus::Unauthenticated,
            bili_cli_auth_status: AuthStatus::Unauthenticated,
            douyin_cli_auth_status: douyin_status,
            remote_uid: None,
            remote_nickname: None,
            remote_avatar_url: None,
            expires_at: None,
            last_checked_at: None,
            created_at: now,
            updated_at: now,
        };

        let data_dir = self.current_data_dir();
        if let Err(e) = ensure_account_dir(&data_dir, &acc) {
            return MessageBody::Error {
                code: "account_dir_failed".into(),
                message: e,
            };
        }
        if let Err(e) = self.store.upsert_publish_account(&acc) {
            return MessageBody::Error {
                code: "account_save_failed".into(),
                message: e.to_string(),
            };
        }
        MessageBody::PublishAccountsList {
            accounts: self.list_publish_accounts(),
        }
    }

    pub(crate) async fn handle_update_publish_account(
        &self,
        req: UpdatePublishAccountRequest,
    ) -> MessageBody {
        let Ok(Some(mut acc)) = self.store.get_publish_account(&req.account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{}'", req.account_id),
            };
        };
        if let Some(alias) = req.alias.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            acc.alias = alias;
        }
        if let Some(is_def) = req.is_default {
            acc.is_default = is_def;
        }
        acc.updated_at = unix_now();
        if let Err(e) = self.store.upsert_publish_account(&acc) {
            return MessageBody::Error {
                code: "account_update_failed".into(),
                message: e.to_string(),
            };
        }
        MessageBody::PublishAccountsList {
            accounts: self.list_publish_accounts(),
        }
    }

    pub(crate) async fn handle_delete_publish_account(&self, account_id: &str) -> MessageBody {
        let Ok(Some(acc)) = self.store.get_publish_account(account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{account_id}'"),
            };
        };
        let data_dir = self.current_data_dir();
        let cred_dir = account_credential_dir(&data_dir, &acc);
        if cred_dir.exists() {
            let _ = std::fs::remove_dir_all(&cred_dir);
        }
        if let Err(e) = self.store.delete_publish_account(account_id) {
            return MessageBody::Error {
                code: "account_delete_failed".into(),
                message: e.to_string(),
            };
        }
        MessageBody::PublishAccountsList {
            accounts: self.list_publish_accounts(),
        }
    }

    pub(crate) async fn handle_refresh_publish_account(
        &self,
        req: RefreshPublishAccountRequest,
    ) -> MessageBody {
        let Ok(Some(mut acc)) = self.store.get_publish_account(&req.account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{}'", req.account_id),
            };
        };
        self.refresh_account_adapters(&mut acc).await;
        acc.last_checked_at = Some(unix_now());
        acc.updated_at = unix_now();
        let _ = self.store.upsert_publish_account(&acc);
        MessageBody::PublishAccountsList {
            accounts: self.list_publish_accounts(),
        }
    }

    pub(crate) async fn handle_logout_publish_account(
        &self,
        req: LogoutPublishAccountRequest,
    ) -> MessageBody {
        let Ok(Some(mut acc)) = self.store.get_publish_account(&req.account_id) else {
            return MessageBody::Error {
                code: "account_not_found".into(),
                message: format!("unknown Publish Account '{}'", req.account_id),
            };
        };
        let data_dir = self.current_data_dir();
        let acc_dir = account_credential_dir(&data_dir, &acc);
        let clear_biliup = req.adapter.is_none() || req.adapter == Some(PublishAdapterKind::Biliup);
        let clear_bili =
            req.adapter.is_none() || req.adapter == Some(PublishAdapterKind::BilibiliCli);
        let clear_douyin =
            req.adapter.is_none() || req.adapter == Some(PublishAdapterKind::DouyinOpenCli);

        if acc.platform == PublishPlatform::Bilibili {
            if clear_biliup {
                let _ = std::fs::remove_file(biliup_cookie_path(&acc_dir));
                acc.biliup_auth_status = AuthStatus::Unauthenticated;
            }
            if clear_bili {
                let _ = self.logout_bilibili_cli(&acc_dir).await;
                let _ = std::fs::remove_dir_all(bili_cli_home_dir(&acc_dir));
                acc.bili_cli_auth_status = AuthStatus::Unauthenticated;
            }
        } else if acc.platform == PublishPlatform::Douyin && clear_douyin {
            let _ = self.logout_douyin_cli(&acc_dir).await;
            let _ = std::fs::remove_dir_all(douyin_auth_dir(&acc_dir));
            acc.douyin_cli_auth_status = AuthStatus::Unauthenticated;
        }
        acc.expires_at = None;
        acc.updated_at = unix_now();
        let _ = self.store.upsert_publish_account(&acc);
        if acc_dir.exists() {
            let _ = set_owner_only_permissions(&acc_dir, true);
        }
        MessageBody::PublishAccountsList {
            accounts: self.list_publish_accounts(),
        }
    }
}
