use adm_ipc::MessageBody;

use crate::manager::DownloadManager;

impl DownloadManager {
    pub(crate) async fn handle_publish_message(&self, body: MessageBody) -> MessageBody {
        match body {
            MessageBody::ListPublishAccounts => MessageBody::PublishAccountsList {
                accounts: self.list_publish_accounts(),
            },
            MessageBody::CreatePublishAccount(req) => {
                self.handle_create_publish_account(req).await
            }
            MessageBody::UpdatePublishAccount(req) => {
                self.handle_update_publish_account(req).await
            }
            MessageBody::DeletePublishAccount { account_id } => {
                self.handle_delete_publish_account(&account_id).await
            }
            MessageBody::StartPublishAccountLogin(req) => {
                self.handle_start_publish_account_login(req).await
            }
            MessageBody::CancelPublishAccountLogin { session_id } => {
                self.handle_cancel_publish_account_login(&session_id)
            }
            MessageBody::RefreshPublishAccountStatus(req) => {
                self.handle_refresh_publish_account(req).await
            }
            MessageBody::LogoutPublishAccount(req) => {
                self.handle_logout_publish_account(req).await
            }
            MessageBody::ListDouyinPublishedVideos(req) => {
                self.handle_list_douyin_videos(req).await
            }
            MessageBody::ListPublishTasks => MessageBody::PublishTasksList {
                tasks: self.list_publish_tasks(),
            },
            MessageBody::SubmitPublishDraft(req) => self.handle_submit_publish_draft(req).await,
            MessageBody::CancelPublishTask { publish_task_id } => {
                self.handle_cancel_publish_task(&publish_task_id).await
            }
            MessageBody::RetryPublishTask { publish_task_id } => {
                self.handle_retry_publish_task(&publish_task_id).await
            }
            MessageBody::DeletePublishTask { publish_task_id } => {
                self.handle_delete_publish_task(&publish_task_id)
            }
            MessageBody::SetTaskPublishDraftOnComplete { task_id, enabled } => {
                self.handle_set_task_publish_draft_on_complete(&task_id, enabled)
                    .await
            }
            MessageBody::DeleteBilibiliDynamic {
                account_id,
                dynamic_id,
            } => {
                self.handle_delete_bilibili_dynamic(&account_id, &dynamic_id)
                    .await
            }
            MessageBody::TriggerManualPublishHandoff { publish_task_id } => {
                self.handle_trigger_manual_publish_handoff(&publish_task_id)
                    .await
            }
            MessageBody::CompleteManualPublishTask(req) => {
                self.handle_complete_manual_publish_task(req).await
            }
            _ => MessageBody::Error {
                code: "unexpected_message".into(),
                message: "daemon cannot handle this client message type".into(),
            },
        }
    }
}
