//! Remote/local ZIP archive inspection panel allowing directory preview and entry selection.

use std::collections::HashSet;

use adm_desktop_core::format::format_bytes;
use adm_ipc::{MessageBody, TaskStatusDto, ZipEntryInfoDto};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::Checkbox;

use crate::context::AppCtx;
use crate::ui::kit::{card, hstack, muted_text, subtle_button, title_text};

#[derive(Clone)]
pub struct ZipPreviewState {
    pub tracked_task: Signal<String>,
    pub entries: Signal<Option<Vec<ZipEntryInfoDto>>>,
    pub total_bytes: Signal<u64>,
    pub selected_paths: Signal<HashSet<String>>,
}

impl ZipPreviewState {
    pub fn new() -> Self {
        Self {
            tracked_task: Signal::new(String::new()),
            entries: Signal::new(None),
            total_bytes: Signal::new(0),
            selected_paths: Signal::new(HashSet::new()),
        }
    }

    pub fn sync_for_task(&self, task_id: &str) {
        if self.tracked_task.get() != task_id {
            self.tracked_task.set(task_id.to_string());
            self.entries.set(None);
            self.total_bytes.set(0);
            self.selected_paths.set(HashSet::new());
        }
    }
}

impl Default for ZipPreviewState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn zip_preview_panel_node(
    ctx: &AppCtx,
    task: &TaskStatusDto,
    local: &ZipPreviewState,
) -> WidgetNode {
    local.sync_for_task(&task.task_id);
    let ins = ctx.strings().inspector;

    let mut items = Vec::new();
    let entries_opt = local.entries.get().or_else(|| {
        ctx.async_results
            .zip_preview
            .get()
            .filter(|z| z.url == task.url)
            .map(|z| z.entries)
    });
    let total_bytes = {
        let local_total = local.total_bytes.get();
        if local_total > 0 {
            local_total
        } else {
            ctx.async_results
                .zip_preview
                .get()
                .filter(|z| z.url == task.url)
                .map(|z| z.total_bytes)
                .unwrap_or(0)
        }
    };
    let count_badge = entries_opt
        .as_ref()
        .map(|list| format!("{} {}", list.len(), ins.zip_entries_count))
        .unwrap_or_default();

    items.push(hstack(
        vec![title_text(ins.zip_title, 12.5), muted_text(count_badge)],
        6.0,
        FlexAlign::SpaceBetween,
    ));

    let ipc = ctx.ipc.clone();
    let url = task.url.clone();
    let headers = task.headers.clone();
    items.push(subtle_button(ins.zip_preview_btn, move || {
        if !url.trim().is_empty() {
            ipc.send(MessageBody::PreviewRemoteZip {
                url: url.clone(),
                headers: headers.clone(),
                proxy_override: None,
            });
        }
    }));

    if let Some(list) = entries_opt {
        if list.is_empty() {
            items.push(muted_text(ins.zip_empty));
        } else {
            let selected = local.selected_paths.get();
            for entry in list.iter().take(60) {
                let checked = Signal::new(selected.contains(&entry.path));
                let sel_sig = local.selected_paths.clone();
                let path = entry.path.clone();
                let label = format!(
                    "{}{} ({} → {})",
                    if entry.is_dir { "📁 " } else { "" },
                    entry.path,
                    format_bytes(entry.compressed_size),
                    format_bytes(entry.uncompressed_size),
                );
                items.push(WidgetNode::component(
                    Checkbox::new(label, checked).on_change(move |is_checked| {
                        let mut next = sel_sig.get();
                        if is_checked {
                            next.insert(path.clone());
                        } else {
                            next.remove(&path);
                        }
                        sel_sig.set(next);
                    }),
                ));
            }
            if !selected.is_empty() {
                let cb = std::sync::Arc::clone(&ctx.clipboard);
                let sel_copy = local.selected_paths.clone();
                let c_notice = ctx.clone();
                let copied_msg = ins.copy_done.to_string();
                items.push(subtle_button(
                    format!(
                        "{} ({})",
                        ctx.strings().context_menu.copy_url,
                        selected.len()
                    ),
                    move || {
                        let mut paths: Vec<String> = sel_copy.get().into_iter().collect();
                        paths.sort();
                        cb.write_text(&paths.join("\n"));
                        c_notice.update_state(|s| s.ui.transient_notice = Some(copied_msg.clone()));
                    },
                ));
            }
            if total_bytes > 0 {
                items.push(muted_text(format!(
                    "Archive: {}",
                    format_bytes(total_bytes)
                )));
            }
        }
    }

    card(items, 6.0)
}
