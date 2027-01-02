//! Independent frameless always-on-top Floating Drop Target OS child window supporting
//! `ExternalDrop` file/URL capture, frameless window dragging (`drag_window`), live aggregate
//! speed display, Speed Limiter toggle, focus main window, and hide drop target.

use std::collections::HashMap;
use std::sync::Arc;

use adm_desktop_core::format::format_speed;
use adm_desktop_core::native_ops::{extract_urls_from_drop_text, extract_urls_from_link_file};
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::{MessageBody, OfferDownloadRequest};
use ironside_core::component::{
    BuildContext, ClipboardText, Component, DropPayload, Event, EventPropagation, ExternalDropKind,
    WidgetNode,
};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, hstack, muted_text, primary_button, status_badge, subtle_button, title_text, vstack,
};

pub struct DropTargetWindow {
    pub ctx: AppCtx,
    manual_url: Signal<TextEditor>,
    feedback: Signal<Option<String>>,
    hovering: Signal<bool>,
}

impl DropTargetWindow {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            manual_url: Signal::new(TextEditor::new()),
            feedback: Signal::new(None),
            hovering: Signal::new(false),
        }
    }

    fn emit_offers(ctx: &AppCtx, urls: Vec<String>, feedback: &Signal<Option<String>>) {
        let w = ctx.strings().windows;
        if urls.is_empty() {
            feedback.set(Some(w.drop_no_url_notice.to_string()));
            return;
        }
        let count = urls.len();
        for url in urls {
            ctx.ipc
                .send(MessageBody::OfferDownload(OfferDownloadRequest {
                    url,
                    headers: HashMap::new(),
                    method: Some("GET".into()),
                    ..OfferDownloadRequest::default()
                }));
        }
        feedback.set(Some(format!("{} {count}", w.drop_captured_prefix)));
    }
}

impl Component for DropTargetWindow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let app_ctx = self.ctx.clone();
        let fb_drop = self.feedback.clone();
        let hov_sig = self.hovering.clone();
        ctx.on_event(move |ev| {
            let Event::ExternalDrop(drop) = ev else {
                return EventPropagation::Continue;
            };
            match &drop.kind {
                ExternalDropKind::Hover { .. } => {
                    hov_sig.set(true);
                    EventPropagation::Stop
                }
                ExternalDropKind::Cancel => {
                    hov_sig.set(false);
                    EventPropagation::Stop
                }
                ExternalDropKind::Drop { payload, .. } => {
                    hov_sig.set(false);
                    let urls: Vec<String> = match payload {
                        DropPayload::Url(u) => extract_urls_from_drop_text(u),
                        DropPayload::Text(t) => extract_urls_from_drop_text(t),
                        DropPayload::Files(files) => files
                            .iter()
                            .filter_map(|f| f.path.as_ref())
                            .flat_map(|p| extract_urls_from_link_file(p).unwrap_or_default())
                            .collect(),
                        _ => Vec::new(),
                    };
                    Self::emit_offers(&app_ctx, urls, &fb_drop);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            }
        });

        let st = self.ctx.state.get();
        let w = self.ctx.strings().windows;
        let tokens = current_theme_tokens();
        let speed = format_speed(st.total_speed_bps());
        let is_hover = self.hovering.get();

        let host_drag = self.ctx.host.clone();
        let host_main = self.ctx.host.clone();
        let host_lim = self.ctx.host.clone();
        let host_hide = self.ctx.host.clone();
        let cb = Arc::clone(&self.ctx.clipboard);
        let url_paste = self.manual_url.clone();
        let c_sub = self.ctx.clone();
        let url_sub = self.manual_url.clone();
        let fb_sub = self.feedback.clone();

        let mut rows = vec![
            hstack(
                vec![
                    title_text(w.drop_title, 12.5),
                    hstack(
                        vec![
                            status_badge(speed, tokens.accent_primary),
                            subtle_button("✥", move || {
                                (host_drag.drag_child_window)(WindowKey::DropTarget);
                            }),
                            subtle_button("×", move || {
                                (host_hide.send_window_host_command)(
                                    WindowHostCommand::HideDropTarget,
                                );
                            }),
                        ],
                        4.0,
                        FlexAlign::End,
                    ),
                ],
                6.0,
                FlexAlign::SpaceBetween,
            ),
            body_text(if is_hover {
                w.drop_active_hint
            } else {
                w.drop_idle_hint
            }),
            hstack(
                vec![
                    WidgetNode::component(
                        TextInput::new(self.manual_url.clone())
                            .placeholder(w.drop_url_placeholder)
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(126.0),
                    ),
                    subtle_button(w.drop_paste_btn, move || {
                        if let ClipboardText::Ready(Some(t)) = cb.read_text() {
                            url_paste.set(TextEditor::with_text(t));
                        }
                    }),
                    primary_button(w.drop_submit_btn, move || {
                        let urls = extract_urls_from_drop_text(&url_sub.get().text);
                        Self::emit_offers(&c_sub, urls, &fb_sub);
                        url_sub.set(TextEditor::new());
                    }),
                ],
                4.0,
                FlexAlign::Start,
            ),
        ];

        if let Some(msg) = self.feedback.get() {
            rows.push(muted_text(msg));
        }

        rows.push(hstack(
            vec![
                subtle_button(w.drop_ctx_show_main, move || {
                    (host_main.send_window_host_command)(WindowHostCommand::FocusMainWindow);
                }),
                subtle_button(w.drop_ctx_toggle_limiter, move || {
                    (host_lim.send_window_host_command)(WindowHostCommand::ToggleSpeedLimiter);
                }),
            ],
            6.0,
            FlexAlign::SpaceBetween,
        ));

        vstack(rows, 6.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Stretch,
                gap: 6.0,
            })),
            padding: Some(Insets::all(10.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: if is_hover { 2.0 } else { 1.0 },
                color: if is_hover {
                    tokens.accent_primary
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            ..Style::default()
        })
    }
}
