//! Task context menu items and unified command dispatch shared by table right-click menu and
//! action buttons.

use adm_desktop_core::i18n::Strings;
use adm_desktop_core::state::{
    ActiveDialog, PublishDraftSeed, is_completed_status, is_video_download_task,
};
use adm_desktop_core::window_types::WindowKey;
use adm_ipc::MessageBody;
use ironside_widget::ContextMenuItem;

use crate::context::AppCtx;

pub const ACT_RESUME: &str = "resume";
pub const ACT_PAUSE: &str = "pause";
pub const ACT_PROGRESS_WIN: &str = "progress_window";
pub const ACT_INSPECT: &str = "inspect";
pub const ACT_OPEN_FILE: &str = "open_file";
pub const ACT_REVEAL: &str = "reveal_in_folder";
pub const ACT_COPY_URL: &str = "copy_url";
pub const ACT_PROPERTIES: &str = "properties";
pub const ACT_ADDR_REFRESH: &str = "address_refresh";
pub const ACT_REDOWNLOAD: &str = "redownload";
pub const ACT_PUBLISH: &str = "publish_platform";
pub const ACT_BATCH_DIR: &str = "batch_save_dir";
pub const ACT_CLEAR_DONE: &str = "clear_completed";
pub const ACT_DELETE: &str = "delete_tasks";

pub fn build_context_menu_items(s: &'static Strings) -> Vec<ContextMenuItem> {
    let cm = s.context_menu;
    vec![
        ContextMenuItem::new(ACT_RESUME, s.top_bar.resume_selected),
        ContextMenuItem::new(ACT_PAUSE, s.top_bar.pause_selected),
        ContextMenuItem::new(ACT_INSPECT, s.inspector.title),
        ContextMenuItem::new(ACT_PROGRESS_WIN, cm.open_progress_window),
        ContextMenuItem::new(ACT_OPEN_FILE, cm.open_file),
        ContextMenuItem::new(ACT_REVEAL, cm.reveal_in_folder),
        ContextMenuItem::new(ACT_COPY_URL, cm.copy_url),
        ContextMenuItem::new(ACT_PROPERTIES, cm.properties),
        ContextMenuItem::new(ACT_ADDR_REFRESH, cm.begin_address_refresh),
        ContextMenuItem::new(ACT_REDOWNLOAD, cm.redownload),
        ContextMenuItem::new(ACT_PUBLISH, s.creator.action_publish_to_platform),
        ContextMenuItem::new(ACT_BATCH_DIR, cm.batch_save_dir),
        ContextMenuItem::new(ACT_CLEAR_DONE, cm.clear_completed),
        ContextMenuItem::new(ACT_DELETE, cm.delete_tasks),
    ]
}

pub fn dispatch_task_action(ctx: &AppCtx, task_id: &str, action_id: &str) {
    let st = ctx.state.get();
    let target_ids: Vec<String> = if st.selected_ids.contains(&task_id.to_string()) {
        st.selected_ids.clone()
    } else {
        vec![task_id.to_string()]
    };
    let primary = st.tasks.get(task_id).cloned();

    match action_id {
        ACT_RESUME => {
            for id in target_ids {
                ctx.ipc.send(MessageBody::ResumeTask { task_id: id });
            }
            ctx.ipc.send(MessageBody::ListTasks);
        }
        ACT_PAUSE => {
            for id in target_ids {
                ctx.ipc.send(MessageBody::CancelTask { task_id: id });
            }
            ctx.ipc.send(MessageBody::ListTasks);
        }
        ACT_INSPECT => {
            ctx.update_state(|s| s.active_inspector_id = Some(task_id.to_string()));
        }
        ACT_PROGRESS_WIN => {
            (ctx.host.open_child_window)(WindowKey::Progress(task_id.to_string()));
        }
        ACT_OPEN_FILE => {
            ctx.ipc.send(MessageBody::OpenTaskFile {
                task_id: task_id.to_string(),
            });
        }
        ACT_REVEAL => {
            ctx.ipc.send(MessageBody::RevealTaskInFolder {
                task_id: task_id.to_string(),
            });
        }
        ACT_COPY_URL => {
            if let Some(task) = primary {
                ctx.clipboard.write_text(&task.url);
                let msg = ctx.strings().inspector.copy_done.to_string();
                ctx.update_state(|s| s.ui.transient_notice = Some(msg));
            }
        }
        ACT_PROPERTIES => {
            ctx.update_state(|s| {
                s.open_dialog(ActiveDialog::TaskProperties {
                    task_id: task_id.to_string(),
                });
            });
        }
        ACT_ADDR_REFRESH => {
            if let Some(task) = primary
                && !is_completed_status(&task.status)
            {
                if task.awaiting_address_refresh {
                    ctx.ipc.send(MessageBody::CancelAddressRefresh {
                        task_id: task.task_id,
                    });
                } else {
                    ctx.ipc.send(MessageBody::BeginAddressRefresh {
                        task_id: task.task_id,
                    });
                }
            }
        }
        ACT_REDOWNLOAD => {
            for id in target_ids {
                ctx.ipc.send(MessageBody::RedownloadTask { task_id: id });
            }
            ctx.ipc.send(MessageBody::ListTasks);
        }
        ACT_PUBLISH => {
            if let Some(task) = primary
                && is_completed_status(&task.status)
                && is_video_download_task(&task)
            {
                let seed = PublishDraftSeed::from_download_task(&task);
                ctx.update_state(|s| s.open_dialog(ActiveDialog::PublishDraft(seed)));
            }
        }
        ACT_BATCH_DIR => {
            ctx.update_state(|s| {
                s.open_dialog(ActiveDialog::BatchSaveDir {
                    task_ids: target_ids,
                });
            });
        }
        ACT_CLEAR_DONE => {
            ctx.ipc
                .send_and_refresh_tasks(MessageBody::ClearCompletedTasks {
                    delete_files: false,
                });
        }
        ACT_DELETE => {
            ctx.update_state(|s| {
                s.open_dialog(ActiveDialog::DeleteTasks {
                    task_ids: target_ids,
                });
            });
        }
        _ => {}
    }
}
