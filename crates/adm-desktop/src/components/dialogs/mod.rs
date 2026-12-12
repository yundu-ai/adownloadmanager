pub mod add_download;
pub mod add_media;
pub mod batch_io;
pub mod batch_ops;
pub mod clipboard_import;
pub mod media_probe;
pub mod task_properties;
pub mod update_modal;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::dialogs::add_download::AddDownloadDialog;
use crate::components::dialogs::add_media::AddMediaDialog;
use crate::components::dialogs::batch_io::BatchIoDialog;
use crate::components::dialogs::batch_ops::{
    BatchSaveDirDialog, DeleteTasksDialog, DuplicateUrlModal,
};
use crate::components::dialogs::clipboard_import::ClipboardImportDialog;
use crate::components::dialogs::task_properties::TaskPropertiesDialog;
use crate::components::dialogs::update_modal::UpdateAvailableModal;
use crate::components::publish::PublishDraftDialog;
use crate::state::{ActiveDialog, DesktopState};

/// Central modal host mounting active task action dialogs and queued duplicate-URL prompts.
#[component]
pub fn DialogHost(state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let active = snap.ui.active_dialog.clone();
    let pending_dup = snap.pending_duplicates.first().cloned();
    drop(snap);

    rsx! {
        if let Some(dialog) = active {
            match dialog {
                ActiveDialog::AddDownload { initial_url } => rsx! {
                    AddDownloadDialog { state, ipc: ipc.clone(), initial_url }
                },
                ActiveDialog::AddMedia { initial_url } => rsx! {
                    AddMediaDialog { state, ipc: ipc.clone(), initial_url }
                },
                ActiveDialog::TaskProperties { task_id } => rsx! {
                    TaskPropertiesDialog { state, ipc: ipc.clone(), task_id }
                },
                ActiveDialog::ClipboardImport => rsx! {
                    ClipboardImportDialog { state, ipc: ipc.clone() }
                },
                ActiveDialog::BatchIo { initial_tab } => rsx! {
                    BatchIoDialog { state, ipc: ipc.clone(), initial_tab }
                },
                ActiveDialog::BatchSaveDir { task_ids } => rsx! {
                    BatchSaveDirDialog { state, ipc: ipc.clone(), task_ids }
                },
                ActiveDialog::DeleteTasks { task_ids } => rsx! {
                    DeleteTasksDialog { state, ipc: ipc.clone(), task_ids }
                },
                ActiveDialog::PublishDraft(seed) => rsx! {
                    PublishDraftDialog { state, ipc: ipc.clone(), seed }
                },
                ActiveDialog::UpdateAvailable => rsx! {
                    UpdateAvailableModal { state, ipc: ipc.clone() }
                },
            }
        }
        if let Some(pending) = pending_dup {
            DuplicateUrlModal { state, ipc, pending }
        }
    }
}
