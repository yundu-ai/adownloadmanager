//! Central modal `DialogHost` caching the active dialog component instance across parent
//! `TaskProgress` rebuilds so open modal form state is preserved until dismissed.

pub mod add_download;
pub mod add_media;
pub mod batch_io;
pub mod batch_ops;
pub mod clipboard_import;
pub mod task_properties;
pub mod update_and_power;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use adm_desktop_core::state::ActiveDialog;
use ironside_core::component::{BuildContext, Component, WidgetNode};

use crate::context::AppCtx;
use crate::ui::publish::PublishDraftDialog;
use add_download::AddDownloadDialog;
use add_media::AddMediaDialog;
use batch_io::BatchIoDialog;
use batch_ops::{BatchSaveDirDialog, DeleteTasksDialog, DuplicateUrlModal};
use clipboard_import::ClipboardImportDialog;
use task_properties::TaskPropertiesDialog;
use update_and_power::{PowerCountdownModal, UpdateAvailableModal};

#[derive(Clone)]
enum CachedDialog {
    AddDownload(AddDownloadDialog),
    AddMedia(AddMediaDialog),
    TaskProperties(TaskPropertiesDialog),
    ClipboardImport(ClipboardImportDialog),
    BatchIo(BatchIoDialog),
    BatchSaveDir(BatchSaveDirDialog),
    DeleteTasks(DeleteTasksDialog),
    PublishDraft(PublishDraftDialog),
    UpdateAvailable(UpdateAvailableModal),
}

impl CachedDialog {
    fn from_active(ctx: AppCtx, dialog: &ActiveDialog) -> Self {
        match dialog.clone() {
            ActiveDialog::AddDownload { initial_url } => {
                Self::AddDownload(AddDownloadDialog::new(ctx, initial_url))
            }
            ActiveDialog::AddMedia { initial_url } => {
                Self::AddMedia(AddMediaDialog::new(ctx, initial_url))
            }
            ActiveDialog::TaskProperties { task_id } => {
                Self::TaskProperties(TaskPropertiesDialog::new(ctx, task_id))
            }
            ActiveDialog::ClipboardImport => Self::ClipboardImport(ClipboardImportDialog::new(ctx)),
            ActiveDialog::BatchIo { initial_tab } => {
                Self::BatchIo(BatchIoDialog::new(ctx, initial_tab))
            }
            ActiveDialog::BatchSaveDir { task_ids } => {
                Self::BatchSaveDir(BatchSaveDirDialog::new(ctx, task_ids))
            }
            ActiveDialog::DeleteTasks { task_ids } => {
                Self::DeleteTasks(DeleteTasksDialog::new(ctx, task_ids))
            }
            ActiveDialog::PublishDraft(seed) => {
                Self::PublishDraft(PublishDraftDialog::new(ctx, seed))
            }
            ActiveDialog::UpdateAvailable => Self::UpdateAvailable(UpdateAvailableModal::new(ctx)),
        }
    }

    fn into_node(self) -> WidgetNode {
        match self {
            Self::AddDownload(d) => WidgetNode::component(d),
            Self::AddMedia(d) => WidgetNode::component(d),
            Self::TaskProperties(d) => WidgetNode::component(d),
            Self::ClipboardImport(d) => WidgetNode::component(d),
            Self::BatchIo(d) => WidgetNode::component(d),
            Self::BatchSaveDir(d) => WidgetNode::component(d),
            Self::DeleteTasks(d) => WidgetNode::component(d),
            Self::PublishDraft(d) => WidgetNode::component(d),
            Self::UpdateAvailable(d) => WidgetNode::component(d),
        }
    }
}

#[derive(Clone)]
pub struct DialogHost {
    pub ctx: AppCtx,
    cached: Rc<RefCell<Option<(ActiveDialog, CachedDialog)>>>,
}

impl DialogHost {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            cached: Rc::new(RefCell::new(None)),
        }
    }
}

impl Component for DialogHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let mut children = Vec::new();

        if let Some(dialog) = st.ui.active_dialog.clone() {
            let mut slot = self.cached.borrow_mut();
            let cached = match slot.as_ref() {
                Some((prev_key, prev_dlg)) if prev_key == &dialog => prev_dlg.clone(),
                _ => {
                    let created = CachedDialog::from_active(self.ctx.clone(), &dialog);
                    *slot = Some((dialog, created.clone()));
                    created
                }
            };
            drop(slot);
            children.push(cached.into_node());
        } else {
            *self.cached.borrow_mut() = None;
        }

        if let Some(pending) = st.pending_duplicates.first().cloned() {
            children.push(WidgetNode::component(DuplicateUrlModal::new(
                self.ctx.clone(),
                pending,
            )));
        }

        if st.power_countdown.is_some() {
            children.push(WidgetNode::component(PowerCountdownModal::new(
                self.ctx.clone(),
            )));
        }

        if children.is_empty() {
            WidgetNode::empty()
        } else {
            WidgetNode::container(children)
        }
    }
}
