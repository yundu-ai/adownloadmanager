//! QR Code Login modal rendering local PNG QR bitmaps via Ironside's `BitmapTextureRegistry`
//! and `WidgetNode::image_with_alt`, while preserving ASCII `qr_text` fallback.

use adm_ipc::{MessageBody, PublishAccountAuthEvent, StartPublishAccountLoginRequest};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::{FlexAlign, Style};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, danger_button, hstack, modal_overlay, muted_text, primary_button, status_badge,
    subtle_button,
};

pub struct QrAuthModal {
    pub ctx: AppCtx,
    pub event: PublishAccountAuthEvent,
}

impl QrAuthModal {
    pub fn new(ctx: AppCtx, event: PublishAccountAuthEvent) -> Self {
        Self { ctx, event }
    }
}

impl Component for QrAuthModal {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let c_esc = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                c_esc.update_state(|st| st.creator.active_qr_auth = None);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let cs = self.ctx.strings().creator;
        let tokens = current_theme_tokens();
        let ev = &self.event;
        let is_active = matches!(ev.state.as_str(), "qr_ready" | "polling");
        let can_retry = matches!(ev.state.as_str(), "timeout" | "cancelled" | "error");

        let state_color = match ev.state.as_str() {
            "authenticated" => tokens.status_success,
            "qr_ready" | "polling" => tokens.accent_primary,
            "timeout" | "cancelled" | "error" | "unsupported" => tokens.status_danger,
            _ => tokens.text_muted,
        };

        let mut body = vec![
            hstack(
                vec![
                    status_badge(ev.state.clone(), state_color),
                    muted_text(ev.adapter.as_str()),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            body_text(ev.message.clone()),
        ];

        let qr_image_id = ev
            .qr_image_path
            .as_deref()
            .and_then(|p| self.ctx.ensure_local_bitmap(p));
        if let Some(image_id) = qr_image_id {
            body.push(
                WidgetNode::image_with_alt(image_id, "QR Login Code").with_style(Style {
                    width: Some(220.0),
                    height: Some(220.0),
                    ..Style::default()
                }),
            );
        } else if let Some(ref ascii) = ev.qr_text {
            body.push(body_text(ascii.clone()));
        }

        let mut actions = Vec::new();
        if is_active {
            let ipc = self.ctx.ipc.clone();
            let sid = ev.session_id.clone();
            actions.push(danger_button(cs.qr_btn_cancel, move || {
                ipc.send(MessageBody::CancelPublishAccountLogin {
                    session_id: sid.clone(),
                });
            }));
        }
        if can_retry {
            let ipc = self.ctx.ipc.clone();
            let acc_id = ev.account_id.clone();
            let adapter = ev.adapter;
            actions.push(primary_button(cs.qr_btn_retry, move || {
                ipc.send(MessageBody::StartPublishAccountLogin(
                    StartPublishAccountLoginRequest {
                        account_id: acc_id.clone(),
                        adapter,
                    },
                ));
            }));
        }
        let c_close = self.ctx.clone();
        actions.push(subtle_button(cs.qr_btn_close, move || {
            c_close.update_state(|st| st.creator.active_qr_auth = None);
        }));
        body.push(hstack(actions, 8.0, FlexAlign::End));

        modal_overlay(cs.qr_modal_title, 460.0, body)
    }
}
