//! Task Properties & Address Refresh modal.

use std::sync::Arc;

use adm_desktop_core::format::parent_dir_of;
use adm_desktop_core::headers::{format_custom_headers, parse_custom_headers};
use adm_desktop_core::state::is_completed_status;
use adm_ipc::MessageBody;
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Switch, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{
    field_row, grid_cols, hstack, modal_overlay, muted_text, primary_button, subtle_button,
};

#[derive(Clone)]
pub struct TaskPropertiesDialog {
    pub ctx: AppCtx,
    task_id: String,
    url: Signal<TextEditor>,
    filename: Signal<TextEditor>,
    save_dir: Signal<TextEditor>,
    referer: Signal<TextEditor>,
    description: Signal<TextEditor>,
    headers_text: Signal<TextEditor>,
    speed_limit_kbps: Signal<f64>,
    expected_checksum: Signal<TextEditor>,
    ignore_quota: Signal<bool>,
    force_sync: Signal<bool>,
}

impl TaskPropertiesDialog {
    pub fn new(ctx: AppCtx, task_id: String) -> Self {
        let task = ctx.state.get().tasks.get(&task_id).cloned();
        let (url, fname, dir, referer, desc, hdrs, spd, chk, iq, fsync) = match task {
            Some(t) => (
                t.url,
                t.filename,
                parent_dir_of(&t.output_path),
                t.referer.unwrap_or_default(),
                t.description.unwrap_or_default(),
                format_custom_headers(&t.headers),
                t.speed_limit_bps.unwrap_or(0) / 1024,
                t.expected_checksum.unwrap_or_default(),
                t.ignore_quota,
                t.force_sync_without_validator,
            ),
            None => (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                0,
                String::new(),
                false,
                false,
            ),
        };
        Self {
            ctx,
            task_id,
            url: Signal::new(TextEditor::with_text(url)),
            filename: Signal::new(TextEditor::with_text(fname)),
            save_dir: Signal::new(TextEditor::with_text(dir)),
            referer: Signal::new(TextEditor::with_text(referer)),
            description: Signal::new(TextEditor::with_text(desc)),
            headers_text: Signal::new(TextEditor::with_text(hdrs)),
            speed_limit_kbps: Signal::new(spd as f64),
            expected_checksum: Signal::new(TextEditor::with_text(chk)),
            ignore_quota: Signal::new(iq),
            force_sync: Signal::new(fsync),
        }
    }
}

impl Component for TaskPropertiesDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let app_close = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                app_close.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let d = self.ctx.strings().dialogs;
        let task_opt = self.ctx.state.get().tasks.get(&self.task_id).cloned();
        let unfinished = task_opt
            .as_ref()
            .is_some_and(|t| !is_completed_status(&t.status));
        let refreshing = task_opt
            .as_ref()
            .is_some_and(|t| t.awaiting_address_refresh);

        let mut body = vec![
            field_row(
                d.url_label,
                WidgetNode::component(
                    TextInput::new(self.url.clone())
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .width(480.0),
                ),
            ),
            hstack(
                vec![
                    field_row(
                        d.filename_label,
                        WidgetNode::component(
                            TextInput::new(self.filename.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(220.0),
                        ),
                    ),
                    field_row(
                        d.save_dir_label,
                        WidgetNode::component(
                            TextInput::new(self.save_dir.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(250.0),
                        ),
                    ),
                ],
                10.0,
                FlexAlign::Start,
            ),
            hstack(
                vec![
                    field_row(
                        d.referer_label,
                        WidgetNode::component(
                            TextInput::new(self.referer.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(235.0),
                        ),
                    ),
                    field_row(
                        d.description_label,
                        WidgetNode::component(
                            TextInput::new(self.description.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(235.0),
                        ),
                    ),
                ],
                10.0,
                FlexAlign::Start,
            ),
            field_row(
                d.custom_headers_label,
                WidgetNode::component(
                    TextInput::new(self.headers_text.clone())
                        .mode(TextInputMode::MultiLine)
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .width(480.0)
                        .height(54.0),
                ),
            ),
            muted_text(d.headers_secret_hint),
            grid_cols(
                2,
                vec![
                    field_row(
                        d.speed_limit_kbps_label,
                        WidgetNode::component(
                            NumberInput::new(self.speed_limit_kbps.clone(), 0.0, 1_000_000.0)
                                .step(128.0)
                                .precision(0),
                        ),
                    ),
                    field_row(
                        d.expected_checksum_label,
                        WidgetNode::component(
                            TextInput::new(self.expected_checksum.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(260.0),
                        ),
                    ),
                ],
                12.0,
            ),
            grid_cols(
                2,
                vec![
                    WidgetNode::component(Switch::new(
                        self.ctx.strings().inspector.ignore_quota_label,
                        self.ignore_quota.clone(),
                    )),
                    WidgetNode::component(Switch::new(d.force_sync_label, self.force_sync.clone())),
                ],
                12.0,
            ),
        ];

        let mut footer_left = Vec::new();
        if unfinished {
            let ipc_ref = self.ctx.ipc.clone();
            let tid_ref = self.task_id.clone();
            let url_ref = self.url.clone();
            let hdr_ref = self.headers_text.clone();
            let ref_ref = self.referer.clone();
            let btn_label = if refreshing {
                d.cancel_refresh_btn
            } else {
                d.address_refresh_btn
            };
            footer_left.push(subtle_button(btn_label, move || {
                if refreshing {
                    ipc_ref.send(MessageBody::CancelAddressRefresh {
                        task_id: tid_ref.clone(),
                    });
                } else {
                    let new_url = url_ref.get().text.trim().to_string();
                    if !new_url.is_empty() {
                        ipc_ref.send(MessageBody::CompleteAddressRefresh {
                            task_id: tid_ref.clone(),
                            new_url,
                            headers: parse_custom_headers(&hdr_ref.get().text),
                            referer: non_empty(&ref_ref.get().text),
                            cookies: None,
                            user_agent: None,
                            method: None,
                            post_body_b64: None,
                        });
                    } else {
                        ipc_ref.send(MessageBody::BeginAddressRefresh {
                            task_id: tid_ref.clone(),
                        });
                    }
                }
            }));
        }

        let ctx_save = self.ctx.clone();
        let tid_save = self.task_id.clone();
        let url_s = self.url.clone();
        let fn_s = self.filename.clone();
        let dir_s = self.save_dir.clone();
        let ref_s = self.referer.clone();
        let desc_s = self.description.clone();
        let hdr_s = self.headers_text.clone();
        let spd_s = self.speed_limit_kbps.clone();
        let chk_s = self.expected_checksum.clone();
        let iq_s = self.ignore_quota.clone();
        let fs_s = self.force_sync.clone();
        let ctx_cancel = self.ctx.clone();

        body.push(hstack(
            vec![
                hstack(footer_left, 6.0, FlexAlign::Start),
                hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(d.save, move || {
                            let speed_kbps = spd_s.get().max(0.0) as u64;
                            ctx_save.ipc.send_and_refresh_tasks(
                                MessageBody::UpdateTaskProperties {
                                    task_id: tid_save.clone(),
                                    url: non_empty(&url_s.get().text),
                                    filename: non_empty(&fn_s.get().text),
                                    save_dir: non_empty(&dir_s.get().text),
                                    referer: non_empty(&ref_s.get().text),
                                    description: non_empty(&desc_s.get().text),
                                    headers: Some(parse_custom_headers(&hdr_s.get().text)),
                                    speed_limit_bps: Some(
                                        (speed_kbps > 0).then_some(speed_kbps * 1024),
                                    ),
                                    expected_checksum: non_empty(&chk_s.get().text),
                                    force_sync_without_validator: Some(fs_s.get()),
                                    ignore_quota: Some(iq_s.get()),
                                },
                            );
                            ctx_save.update_state(|st| st.close_dialog());
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        ));

        modal_overlay(d.properties_title, 600.0, body)
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}
