//! "Add Download" modal supporting multi-URL entry, directory picker, Category/Queue selection,
//! custom HTTP headers, Basic Auth, split count, per-task speed limiter, and start-now toggle.

use std::sync::Arc;

use adm_desktop_core::headers::build_request_headers;
use adm_desktop_core::native_ops::extract_urls_from_drop_text;
use adm_ipc::{BatchDownloadItem, MessageBody};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{
    NumberInput, Select, SelectOption, Switch, TextInput, TextInputMode, current_theme_tokens,
};

use crate::context::AppCtx;
use crate::ui::kit::{
    field_row, grid_cols, hstack, modal_overlay, muted_text, primary_button, subtle_button,
};

#[derive(Clone)]
pub struct AddDownloadDialog {
    pub ctx: AppCtx,
    urls: Signal<TextEditor>,
    filename: Signal<TextEditor>,
    save_dir: Signal<TextEditor>,
    category: Signal<String>,
    queue_id: Signal<String>,
    max_connections: Signal<f64>,
    speed_limit_kbps: Signal<f64>,
    referer: Signal<TextEditor>,
    username: Signal<TextEditor>,
    password: Signal<TextEditor>,
    custom_headers: Signal<TextEditor>,
    expected_checksum: Signal<TextEditor>,
    start_now: Signal<bool>,
    show_advanced: Signal<bool>,
    error: Signal<Option<String>>,
}

impl AddDownloadDialog {
    pub fn new(ctx: AppCtx, initial_url: Option<String>) -> Self {
        let st = ctx.state.get();
        let default_queue = st
            .queues
            .first()
            .map(|q| q.queue_id.clone())
            .unwrap_or_else(|| "main".to_string());
        Self {
            ctx,
            urls: Signal::new(TextEditor::with_text(initial_url.unwrap_or_default())),
            filename: Signal::new(TextEditor::new()),
            save_dir: Signal::new(TextEditor::with_text(st.settings.download_dir.clone())),
            category: Signal::new(String::new()),
            queue_id: Signal::new(default_queue),
            max_connections: Signal::new(st.settings.default_max_connections as f64),
            speed_limit_kbps: Signal::new(0.0),
            referer: Signal::new(TextEditor::new()),
            username: Signal::new(TextEditor::new()),
            password: Signal::new(TextEditor::new()),
            custom_headers: Signal::new(TextEditor::new()),
            expected_checksum: Signal::new(TextEditor::new()),
            start_now: Signal::new(true),
            show_advanced: Signal::new(false),
            error: Signal::new(None),
        }
    }
}

impl Component for AddDownloadDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let app_close = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                app_close.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let st = self.ctx.state.get();
        let d = self.ctx.strings().dialogs;
        let tokens = current_theme_tokens();

        let mut cat_opts = vec![SelectOption::new("", d.category_auto)];
        cat_opts.extend(
            st.categories
                .iter()
                .map(|c| SelectOption::new(c.id.clone(), c.name.clone())),
        );
        let queue_opts: Vec<SelectOption> = if st.queues.is_empty() {
            vec![SelectOption::new("main", "Main")]
        } else {
            st.queues
                .iter()
                .map(|q| SelectOption::new(q.queue_id.clone(), q.name.clone()))
                .collect()
        };

        let host_pick = self.ctx.host.clone();
        let save_sig = self.save_dir.clone();
        let browse_title = d.save_dir_label;

        let mut body = vec![
            field_row(
                d.url_label,
                WidgetNode::component(
                    TextInput::new(self.urls.clone())
                        .mode(TextInputMode::MultiLine)
                        .placeholder(d.url_placeholder)
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .label(d.url_label)
                        .width(580.0)
                        .height(74.0),
                ),
            ),
            grid_cols(
                2,
                vec![
                    field_row(
                        d.filename_label,
                        WidgetNode::component(
                            TextInput::new(self.filename.clone())
                                .placeholder(d.filename_placeholder)
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(275.0),
                        ),
                    ),
                    field_row(
                        d.save_dir_label,
                        hstack(
                            vec![
                                WidgetNode::component(
                                    TextInput::new(self.save_dir.clone())
                                        .clipboard(Arc::clone(&self.ctx.clipboard))
                                        .width(205.0),
                                ),
                                subtle_button(d.browse, move || {
                                    if let Some(dir) = (host_pick.pick_folder)(browse_title) {
                                        save_sig.set(TextEditor::with_text(dir));
                                    }
                                }),
                            ],
                            6.0,
                            FlexAlign::Start,
                        ),
                    ),
                ],
                12.0,
            ),
            grid_cols(
                2,
                vec![
                    field_row(
                        d.category_label,
                        WidgetNode::component(
                            Select::new(cat_opts, self.category.clone()).width(275.0),
                        ),
                    ),
                    field_row(
                        d.queue_label,
                        WidgetNode::component(
                            Select::new(queue_opts, self.queue_id.clone()).width(275.0),
                        ),
                    ),
                ],
                12.0,
            ),
            grid_cols(
                2,
                vec![
                    field_row(
                        d.max_connections_label,
                        WidgetNode::component(
                            NumberInput::new(self.max_connections.clone(), 1.0, 32.0)
                                .step(1.0)
                                .precision(0),
                        ),
                    ),
                    field_row(
                        d.speed_limit_kbps_label,
                        WidgetNode::component(
                            NumberInput::new(self.speed_limit_kbps.clone(), 0.0, 1_000_000.0)
                                .step(128.0)
                                .precision(0),
                        ),
                    ),
                ],
                12.0,
            ),
            grid_cols(
                2,
                vec![
                    WidgetNode::component(Switch::new(d.start_now, self.start_now.clone())),
                    WidgetNode::component(Switch::new(
                        d.advanced_headers_toggle,
                        self.show_advanced.clone(),
                    )),
                ],
                12.0,
            ),
        ];

        if self.show_advanced.get() {
            body.push(hstack(
                vec![
                    field_row(
                        d.username_label,
                        WidgetNode::component(
                            TextInput::new(self.username.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(150.0),
                        ),
                    ),
                    field_row(
                        d.password_label,
                        WidgetNode::component(
                            TextInput::new(self.password.clone())
                                .mode(TextInputMode::Password)
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(150.0),
                        ),
                    ),
                    field_row(
                        d.referer_label,
                        WidgetNode::component(
                            TextInput::new(self.referer.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(160.0),
                        ),
                    ),
                ],
                8.0,
                FlexAlign::Start,
            ));
            body.push(field_row(
                d.custom_headers_label,
                WidgetNode::component(
                    TextInput::new(self.custom_headers.clone())
                        .mode(TextInputMode::MultiLine)
                        .placeholder(d.custom_headers_placeholder)
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .width(480.0)
                        .height(54.0),
                ),
            ));
            body.push(field_row(
                d.expected_checksum_label,
                WidgetNode::component(
                    TextInput::new(self.expected_checksum.clone())
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .width(480.0),
                ),
            ));
        }

        if let Some(err) = self.error.get() {
            body.push(
                WidgetNode::text(err).with_style(ironside_core::style::Style {
                    color: Some(tokens.status_danger),
                    font_size: Some(12.0),
                    ..ironside_core::style::Style::empty()
                }),
            );
        }

        let ctx_submit = self.ctx.clone();
        let urls_s = self.urls.clone();
        let fn_s = self.filename.clone();
        let dir_s = self.save_dir.clone();
        let cat_s = self.category.clone();
        let q_s = self.queue_id.clone();
        let conn_s = self.max_connections.clone();
        let lim_s = self.speed_limit_kbps.clone();
        let ref_s = self.referer.clone();
        let user_s = self.username.clone();
        let pass_s = self.password.clone();
        let hdr_s = self.custom_headers.clone();
        let chk_s = self.expected_checksum.clone();
        let start_s = self.start_now.clone();
        let err_s = self.error.clone();
        let ctx_cancel = self.ctx.clone();

        body.push(hstack(
            vec![
                muted_text(String::new()),
                hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(d.start_download_btn, move || {
                            let raw_urls = urls_s.get().text;
                            let extracted = extract_urls_from_drop_text(&raw_urls);
                            if extracted.is_empty() {
                                err_s.set(Some(
                                    ctx_submit.strings().windows.drop_no_url_notice.to_string(),
                                ));
                                return;
                            }
                            let headers = build_request_headers(
                                &hdr_s.get().text,
                                &ref_s.get().text,
                                &user_s.get().text,
                                &pass_s.get().text,
                            );
                            let save_dir = non_empty(&dir_s.get().text);
                            let queue_id = non_empty(&q_s.get());
                            let category = non_empty(&cat_s.get());
                            let start_now = start_s.get();

                            if extracted.len() == 1 {
                                let speed_kbps = lim_s.get().max(0.0) as u64;
                                ctx_submit
                                    .ipc
                                    .send_and_refresh_tasks(MessageBody::DownloadFile {
                                        url: extracted[0].clone(),
                                        filename: non_empty(&fn_s.get().text),
                                        headers,
                                        max_connections: Some(
                                            conn_s.get().clamp(1.0, 32.0) as usize
                                        ),
                                        speed_limit_bps: (speed_kbps > 0)
                                            .then_some(speed_kbps * 1024),
                                        conflict_policy: None,
                                        method: Some("GET".into()),
                                        post_body_b64: None,
                                        expected_checksum: non_empty(&chk_s.get().text),
                                        proxy_override: None,
                                        save_dir,
                                        queue_id,
                                        start_now: Some(start_now),
                                        completion_action: None,
                                    });
                            } else {
                                let items = extracted
                                    .into_iter()
                                    .map(|url| BatchDownloadItem {
                                        url,
                                        filename: None,
                                        headers: headers.clone(),
                                        referer: non_empty(&ref_s.get().text),
                                        cookies: None,
                                        user_agent: None,
                                        username: non_empty(&user_s.get().text),
                                        password: non_empty(&pass_s.get().text),
                                        description: None,
                                    })
                                    .collect();
                                ctx_submit.ipc.send_and_refresh_tasks(
                                    MessageBody::BatchDownloadFiles {
                                        items,
                                        queue_id,
                                        category,
                                    },
                                );
                            }
                            ctx_submit.update_state(|st| {
                                st.close_dialog();
                            });
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        ));
        modal_overlay(d.add_download_title, 620.0, body)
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
