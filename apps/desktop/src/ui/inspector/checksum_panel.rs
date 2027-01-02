//! File checksum verification panel (MD5 / SHA-1 / SHA-256) with expected digest comparison.

use std::sync::Arc;

use adm_ipc::{MessageBody, TaskStatusDto};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, hstack, muted_text, primary_button, status_badge, title_text,
};

#[derive(Clone)]
pub struct ChecksumState {
    pub tracked_task: Signal<String>,
    pub algorithm: Signal<String>,
    pub expected: Signal<TextEditor>,
}

impl ChecksumState {
    pub fn new() -> Self {
        Self {
            tracked_task: Signal::new(String::new()),
            algorithm: Signal::new("sha256".to_string()),
            expected: Signal::new(TextEditor::new()),
        }
    }

    pub fn sync_for_task(&self, task: &TaskStatusDto) {
        if self.tracked_task.get() != task.task_id {
            self.tracked_task.set(task.task_id.clone());
            self.expected.set(TextEditor::with_text(
                task.expected_checksum.clone().unwrap_or_default(),
            ));
        }
    }
}

impl Default for ChecksumState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn checksum_panel_node(
    ctx: &AppCtx,
    task: &TaskStatusDto,
    local: &ChecksumState,
) -> WidgetNode {
    local.sync_for_task(task);
    let ins = ctx.strings().inspector;
    let tokens = current_theme_tokens();

    let badge = task.checksum_status.as_deref().map(|st| match st {
        "verified" | "match" => status_badge(ins.checksum_verified, tokens.status_success),
        "mismatch" => status_badge(ins.checksum_mismatch, tokens.status_danger),
        _ => status_badge(ins.checksum_computed, tokens.accent_primary),
    });

    let mut header = vec![title_text(ins.checksum_title, 12.5)];
    if let Some(b) = badge {
        header.push(b);
    }

    let algo_opts = vec![
        SelectOption::new("sha256", "SHA-256"),
        SelectOption::new("sha1", "SHA-1"),
        SelectOption::new("md5", "MD5"),
    ];

    let ipc = ctx.ipc.clone();
    let tid = task.task_id.clone();
    let algo_sig = local.algorithm.clone();
    let exp_sig = local.expected.clone();

    let mut items = vec![
        hstack(header, 6.0, FlexAlign::SpaceBetween),
        hstack(
            vec![
                WidgetNode::component(Select::new(algo_opts, local.algorithm.clone()).width(96.0)),
                WidgetNode::component(
                    TextInput::new(local.expected.clone())
                        .placeholder(ins.checksum_expected_placeholder)
                        .clipboard(Arc::clone(&ctx.clipboard))
                        .label(ins.checksum_expected_placeholder)
                        .width(210.0),
                ),
            ],
            6.0,
            FlexAlign::Start,
        ),
        primary_button(ins.checksum_verify, move || {
            let algo = algo_sig.get();
            let raw = exp_sig.get().text.trim().to_string();
            let formatted = if raw.is_empty() {
                None
            } else if raw.contains(':') {
                Some(raw)
            } else {
                Some(format!("{algo}:{raw}"))
            };
            ipc.send(MessageBody::VerifyTaskChecksum {
                task_id: tid.clone(),
                expected_checksum: formatted,
                algorithm: Some(algo),
            });
        }),
    ];

    if let Some(actual) = task.actual_checksum.as_deref().filter(|v| !v.is_empty()) {
        items.push(muted_text(ins.checksum_actual));
        items.push(body_text(actual));
    }
    if let Some(pp) = task
        .post_process_result
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        items.push(muted_text(ins.post_process_label));
        items.push(body_text(pp));
    }

    card(items, 6.0)
}
