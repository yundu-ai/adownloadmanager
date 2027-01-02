//! Download Quota configuration and QuotaPaused task management panel.

use adm_desktop_core::format::{format_bytes, format_duration};
use adm_desktop_core::helpers::scheduler::quota_paused_tasks;
use adm_ipc::{DownloadQuotaConfig, MessageBody};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, ProgressBar, Switch};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, field_row, hstack, muted_text, primary_button, subtle_button, title_text,
    vstack,
};

#[derive(Clone)]
pub struct QuotaDraft {
    pub initialized: Signal<bool>,
    pub enabled: Signal<bool>,
    pub limit_mb: Signal<f64>,
    pub window_hours: Signal<f64>,
}

impl QuotaDraft {
    pub fn new() -> Self {
        Self {
            initialized: Signal::new(false),
            enabled: Signal::new(false),
            limit_mb: Signal::new(1024.0),
            window_hours: Signal::new(24.0),
        }
    }

    pub fn sync_from(&self, cfg: &DownloadQuotaConfig) {
        if self.initialized.get() {
            return;
        }
        self.initialized.set(true);
        self.enabled.set(cfg.enabled);
        self.limit_mb.set(cfg.limit_mb as f64);
        self.window_hours.set(cfg.window_hours as f64);
    }
}

impl Default for QuotaDraft {
    fn default() -> Self {
        Self::new()
    }
}

pub fn quota_panel_node(ctx: &AppCtx, draft: &QuotaDraft) -> WidgetNode {
    let st = ctx.state.get();
    draft.sync_from(&st.settings.download_quota);
    let sc = ctx.strings().scheduler;

    let mut cards = Vec::new();

    if let Some(ref q) = st.quota {
        cards.push(card(
            vec![
                title_text(ctx.strings().sidebar.quota_title, 13.0),
                WidgetNode::component(
                    ProgressBar::determinate(q.usage_ratio() as f32)
                        .width(420.0)
                        .height(8.0),
                ),
                hstack(
                    vec![
                        body_text(format!(
                            "{}: {}",
                            sc.quota_used_label,
                            format_bytes(q.used_bytes)
                        )),
                        muted_text(format!(
                            "{}: {} · {}: {}",
                            sc.quota_remaining_label,
                            format_bytes(q.remaining_bytes),
                            sc.quota_reset_label,
                            format_duration(q.reset_in_secs)
                        )),
                    ],
                    10.0,
                    FlexAlign::SpaceBetween,
                ),
            ],
            6.0,
        ));
    }

    let ctx_save = ctx.clone();
    let d_save = draft.clone();
    let saved_msg = sc.quota_saved_notice.to_string();
    cards.push(card(
        vec![
            title_text(sc.quota_section_config, 13.0),
            WidgetNode::component(Switch::new(sc.quota_enabled_label, draft.enabled.clone())),
            hstack(
                vec![
                    field_row(
                        sc.quota_limit_mb_label,
                        WidgetNode::component(
                            NumberInput::new(draft.limit_mb.clone(), 1.0, 10_000_000.0)
                                .step(128.0)
                                .precision(0),
                        ),
                    ),
                    field_row(
                        sc.quota_window_hours_label,
                        WidgetNode::component(
                            NumberInput::new(draft.window_hours.clone(), 1.0, 720.0)
                                .step(1.0)
                                .precision(0),
                        ),
                    ),
                ],
                12.0,
                FlexAlign::Start,
            ),
            hstack(
                vec![primary_button(sc.quota_save_btn, move || {
                    let next_settings = ctx_save.update_state(|s| {
                        s.settings.download_quota = DownloadQuotaConfig {
                            enabled: d_save.enabled.get(),
                            limit_mb: d_save.limit_mb.get().max(1.0) as u64,
                            window_hours: d_save.window_hours.get().max(1.0) as u32,
                        };
                        s.ui.transient_notice = Some(saved_msg.clone());
                        s.settings.clone()
                    });
                    ctx_save.ipc.send(MessageBody::UpdateSettings {
                        settings: next_settings,
                    });
                    ctx_save.ipc.send(MessageBody::GetQuotaStatus);
                })],
                8.0,
                FlexAlign::End,
            ),
        ],
        8.0,
    ));

    let paused = quota_paused_tasks(&st);
    let mut paused_rows = vec![title_text(
        format!("{} ({})", sc.quota_paused_section, paused.len()),
        13.0,
    )];
    if paused.is_empty() {
        paused_rows.push(muted_text(sc.quota_paused_empty));
    } else {
        for task in paused {
            let ipc = ctx.ipc.clone();
            let tid = task.task_id.clone();
            paused_rows.push(hstack(
                vec![
                    body_text(task.filename.clone()),
                    subtle_button(sc.quota_ignore_resume_btn, move || {
                        ipc.send(MessageBody::UpdateTaskProperties {
                            task_id: tid.clone(),
                            url: None,
                            filename: None,
                            save_dir: None,
                            referer: None,
                            description: None,
                            headers: None,
                            speed_limit_bps: None,
                            expected_checksum: None,
                            force_sync_without_validator: None,
                            ignore_quota: Some(true),
                        });
                        ipc.send_and_refresh_tasks(MessageBody::ResumeTask {
                            task_id: tid.clone(),
                        });
                    }),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ));
        }
    }
    cards.push(card(paused_rows, 6.0));

    vstack(cards, 10.0)
}
