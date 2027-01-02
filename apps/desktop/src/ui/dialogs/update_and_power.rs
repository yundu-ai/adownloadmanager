//! Quick Update Available modal and Post-Completion Power Action Countdown modal.

use std::collections::HashMap;

use adm_desktop_core::updater::{UpdateCheckStatus, open_release_url};
use adm_ipc::{MessageBody, QueueCompletionAction};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, danger_button, hstack, modal_overlay, muted_text, primary_button, status_badge,
    subtle_button,
};

#[derive(Clone)]
pub struct UpdateAvailableModal {
    pub ctx: AppCtx,
}

impl UpdateAvailableModal {
    pub fn new(ctx: AppCtx) -> Self {
        Self { ctx }
    }
}

impl Component for UpdateAvailableModal {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let c_esc = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let st = self.ctx.state.get();
        let UpdateCheckStatus::Available(info) = &st.update_status else {
            return WidgetNode::empty();
        };
        let d = self.ctx.strings().dialogs;
        let ss = self.ctx.strings().settings;
        let html_url = info.html_url.clone();
        let asset_url = info.asset_download_url.clone();
        let asset_name = info.asset_name.clone();

        let mut actions = vec![
            subtle_button(d.close, {
                let c = self.ctx.clone();
                move || c.update_state(|st| st.close_dialog())
            }),
            subtle_button(ss.btn_open_release_page, move || {
                let _ = open_release_url(&html_url);
            }),
        ];
        if let Some(dl_url) = asset_url {
            let c_dl = self.ctx.clone();
            actions.push(primary_button(ss.btn_download_update, move || {
                c_dl.ipc.send_and_refresh_tasks(MessageBody::DownloadFile {
                    url: dl_url.clone(),
                    filename: asset_name.clone(),
                    headers: HashMap::new(),
                    max_connections: None,
                    speed_limit_bps: None,
                    conflict_policy: None,
                    method: Some("GET".into()),
                    post_body_b64: None,
                    expected_checksum: None,
                    proxy_override: None,
                    save_dir: None,
                    queue_id: None,
                    start_now: Some(true),
                    completion_action: None,
                });
                c_dl.update_state(|st| st.close_dialog());
            }));
        }

        modal_overlay(
            format!("{} v{}", ss.update_available_title, info.latest_version),
            500.0,
            vec![
                muted_text(format!(
                    "v{} → v{}",
                    info.current_version, info.latest_version
                )),
                body_text(info.release_notes.clone()),
                muted_text(ss.update_preserve_notice),
                hstack(actions, 8.0, FlexAlign::End),
            ],
        )
    }
}

#[derive(Clone)]
pub struct PowerCountdownModal {
    pub ctx: AppCtx,
}

impl PowerCountdownModal {
    pub fn new(ctx: AppCtx) -> Self {
        Self { ctx }
    }
}

impl Component for PowerCountdownModal {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let Some(cd) = self.ctx.state.get().power_countdown.clone() else {
            return WidgetNode::empty();
        };
        let c_esc = self.ctx.clone();
        let cid_esc = cd.countdown_id.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.ipc.send(MessageBody::CancelPowerAction {
                    countdown_id: cid_esc.clone(),
                });
                c_esc.update_state(|st| st.power_countdown = None);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let sc = self.ctx.strings().scheduler;
        let tokens = current_theme_tokens();
        let action_label = match cd.action {
            QueueCompletionAction::Shutdown => sc.power_shutdown,
            QueueCompletionAction::Sleep => sc.power_sleep,
            QueueCompletionAction::ExitApp => sc.power_exit,
            QueueCompletionAction::None => sc.power_none,
        };

        let c_cancel = self.ctx.clone();
        let cid = cd.countdown_id.clone();
        modal_overlay(
            sc.power_modal_title,
            420.0,
            vec![
                hstack(
                    vec![
                        status_badge(action_label, tokens.status_danger),
                        body_text(format!("{}s", cd.remaining_secs)),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                muted_text(cd.source),
                hstack(
                    vec![danger_button(sc.power_modal_cancel_btn, move || {
                        c_cancel.ipc.send(MessageBody::CancelPowerAction {
                            countdown_id: cid.clone(),
                        });
                        c_cancel.update_state(|st| st.power_countdown = None);
                    })],
                    8.0,
                    FlexAlign::End,
                ),
            ],
        )
    }
}
