//! Batch Pattern (`[001-100]`, `[a-z]`), `.txt`/`.ef2` Import, and Task Export modal dialog.

use std::sync::Arc;

use adm_desktop_core::headers::build_request_headers;
use adm_desktop_core::state::BatchIoTab;
use adm_ipc::batch_io::{DEFAULT_MAX_BATCH_ITEMS, expand_batch_pattern, extract_clipboard_entries};
use adm_ipc::{BatchDownloadItem, MessageBody};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, field_row, hstack, modal_overlay, muted_text, nav_item, primary_button,
    subtle_button,
};

#[derive(Clone)]
pub struct BatchIoDialog {
    pub ctx: AppCtx,
    active_tab: Signal<String>,
    pattern_url: Signal<TextEditor>,
    referer: Signal<TextEditor>,
    username: Signal<TextEditor>,
    password: Signal<TextEditor>,
    import_text: Signal<TextEditor>,
    export_format: Signal<String>,
    export_scope: Signal<String>,
    queue_id: Signal<String>,
}

impl BatchIoDialog {
    pub fn new(ctx: AppCtx, initial_tab: BatchIoTab) -> Self {
        let tab_key = match initial_tab {
            BatchIoTab::Pattern => "pattern",
            BatchIoTab::Import => "import",
            BatchIoTab::Export => "export",
        };
        let default_q = ctx
            .state
            .get()
            .queues
            .first()
            .map(|q| q.queue_id.clone())
            .unwrap_or_else(|| "main".into());
        Self {
            ctx,
            active_tab: Signal::new(tab_key.to_string()),
            pattern_url: Signal::new(TextEditor::new()),
            referer: Signal::new(TextEditor::new()),
            username: Signal::new(TextEditor::new()),
            password: Signal::new(TextEditor::new()),
            import_text: Signal::new(TextEditor::new()),
            export_format: Signal::new("ef2".into()),
            export_scope: Signal::new("all".into()),
            queue_id: Signal::new(default_q),
        }
    }
}

impl Component for BatchIoDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let app_close = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                app_close.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let b = self.ctx.strings().batch_io;
        let d = self.ctx.strings().dialogs;
        let active = self.active_tab.get();
        let tab_bar = hstack(
            vec![
                nav_item(b.tab_pattern, active == "pattern", {
                    let s = self.active_tab.clone();
                    move || s.set("pattern".into())
                }),
                nav_item(b.tab_import, active == "import", {
                    let s = self.active_tab.clone();
                    move || s.set("import".into())
                }),
                nav_item(b.tab_export, active == "export", {
                    let s = self.active_tab.clone();
                    move || s.set("export".into())
                }),
            ],
            6.0,
            FlexAlign::Start,
        );

        let mut body = vec![tab_bar];

        match self.active_tab.get().as_str() {
            "import" => {
                let host_pick = self.ctx.host.clone();
                let imp_sig = self.import_text.clone();
                let parsed = extract_clipboard_entries(&self.import_text.get().text);
                body.push(subtle_button(b.pick_file_btn, move || {
                    if let Some(path) =
                        (host_pick.pick_open_file)("Import", "Lists", &["txt", "ef2"])
                        && let Ok(content) = std::fs::read_to_string(&path)
                    {
                        imp_sig.set(TextEditor::with_text(content));
                    }
                }));
                body.push(field_row(
                    b.import_paste_label,
                    WidgetNode::component(
                        TextInput::new(self.import_text.clone())
                            .mode(TextInputMode::MultiLine)
                            .placeholder(b.import_paste_placeholder)
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(500.0)
                            .height(100.0),
                    ),
                ));
                if parsed.is_empty() {
                    body.push(muted_text(b.import_empty_hint));
                } else {
                    body.push(body_text(format!("{} items", parsed.len())));
                }
                let ctx_imp = self.ctx.clone();
                let imp_s = self.import_text.clone();
                let q_s = self.queue_id.clone();
                let ctx_cancel = self.ctx.clone();
                body.push(hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(b.import_submit_btn, move || {
                            let items: Vec<BatchDownloadItem> =
                                extract_clipboard_entries(&imp_s.get().text)
                                    .into_iter()
                                    .map(|e| BatchDownloadItem {
                                        url: e.url,
                                        filename: e.filename,
                                        headers: e.headers,
                                        referer: e.referer,
                                        cookies: e.cookies,
                                        user_agent: e.user_agent,
                                        username: e.username,
                                        password: e.password,
                                        description: e.description,
                                    })
                                    .collect();
                            if !items.is_empty() {
                                ctx_imp.ipc.send_and_refresh_tasks(
                                    MessageBody::BatchDownloadFiles {
                                        items,
                                        queue_id: Some(q_s.get()),
                                        category: None,
                                    },
                                );
                                ctx_imp.update_state(|st| st.close_dialog());
                            }
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ));
            }
            "export" => {
                let scope_opts = vec![
                    SelectOption::new("all", b.scope_all),
                    SelectOption::new("selected", b.scope_selected),
                    SelectOption::new("queue", b.scope_queue),
                ];
                let fmt_opts = vec![
                    SelectOption::new("ef2", b.format_ef2),
                    SelectOption::new("txt", b.format_txt),
                ];
                body.push(hstack(
                    vec![
                        field_row(
                            b.export_scope_label,
                            WidgetNode::component(
                                Select::new(scope_opts, self.export_scope.clone()).width(180.0),
                            ),
                        ),
                        field_row(
                            b.export_format_label,
                            WidgetNode::component(
                                Select::new(fmt_opts, self.export_format.clone()).width(210.0),
                            ),
                        ),
                    ],
                    10.0,
                    FlexAlign::Start,
                ));
                let exported = self.ctx.async_results.exported_tasks.get();
                match exported {
                    Some(ref data) => {
                        body.push(muted_text(format!(
                            "{} ({}, {} items)",
                            b.export_preview_label, data.format, data.count
                        )));
                        let preview: String = data.content.chars().take(400).collect();
                        body.push(body_text(preview));
                        let cb_copy = Arc::clone(&self.ctx.clipboard);
                        let content_cp = data.content.clone();
                        let c_notice = self.ctx.clone();
                        let copied_txt = b.copied_notice.to_string();
                        let host_save = self.ctx.host.clone();
                        let content_sv = data.content.clone();
                        let ext_sv = data.format.clone();
                        let c_saved = self.ctx.clone();
                        let saved_txt = b.saved_file_notice.to_string();
                        body.push(hstack(
                            vec![
                                subtle_button(b.copy_clipboard_btn, move || {
                                    cb_copy.write_text(&content_cp);
                                    c_notice.update_state(|s| {
                                        s.ui.transient_notice = Some(copied_txt.clone());
                                    });
                                }),
                                subtle_button(b.save_file_btn, move || {
                                    let default_name = format!("adm-tasks.{ext_sv}");
                                    if let Some(path) = (host_save.pick_save_file)(
                                        b.save_file_btn,
                                        &default_name,
                                        "Export",
                                        &[ext_sv.as_str()],
                                    ) && std::fs::write(&path, &content_sv).is_ok()
                                    {
                                        c_saved.update_state(|s| {
                                            s.ui.transient_notice = Some(saved_txt.clone());
                                        });
                                    }
                                }),
                            ],
                            6.0,
                            FlexAlign::Start,
                        ));
                    }
                    None => body.push(muted_text(b.export_empty_hint)),
                }

                let ctx_exp = self.ctx.clone();
                let fmt_s = self.export_format.clone();
                let scope_s = self.export_scope.clone();
                let q_s = self.queue_id.clone();
                let ctx_cancel = self.ctx.clone();
                body.push(hstack(
                    vec![
                        subtle_button(d.close, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(b.generate_btn, move || {
                            let st = ctx_exp.state.get();
                            let (task_ids, queue_id) = match scope_s.get().as_str() {
                                "selected" => (st.selected_ids.clone(), None),
                                "queue" => (Vec::new(), Some(q_s.get())),
                                _ => (Vec::new(), None),
                            };
                            ctx_exp.ipc.send(MessageBody::ExportTasks {
                                format: fmt_s.get(),
                                task_ids,
                                queue_id,
                            });
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ));
            }
            _ => {
                let tpl = self.pattern_url.get().text;
                let expanded = if tpl.trim().is_empty() {
                    Ok(Vec::new())
                } else {
                    expand_batch_pattern(&tpl, DEFAULT_MAX_BATCH_ITEMS)
                };
                body.push(field_row(
                    b.pattern_url_label,
                    WidgetNode::component(
                        TextInput::new(self.pattern_url.clone())
                            .placeholder(b.pattern_url_placeholder)
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(500.0),
                    ),
                ));
                body.push(muted_text(b.pattern_syntax_hint));
                match &expanded {
                    Ok(list) if !list.is_empty() => {
                        body.push(body_text(format!(
                            "{}: {} ({})",
                            b.pattern_count_prefix,
                            list.len(),
                            list[0]
                        )));
                    }
                    Ok(_) => body.push(muted_text(b.pattern_empty_preview)),
                    Err(e) => body.push(muted_text(e.clone())),
                }
                body.push(hstack(
                    vec![
                        field_row(
                            b.referer_label,
                            WidgetNode::component(
                                TextInput::new(self.referer.clone())
                                    .clipboard(Arc::clone(&self.ctx.clipboard))
                                    .width(170.0),
                            ),
                        ),
                        field_row(
                            b.username_label,
                            WidgetNode::component(
                                TextInput::new(self.username.clone())
                                    .clipboard(Arc::clone(&self.ctx.clipboard))
                                    .width(150.0),
                            ),
                        ),
                        field_row(
                            b.password_label,
                            WidgetNode::component(
                                TextInput::new(self.password.clone())
                                    .mode(TextInputMode::Password)
                                    .clipboard(Arc::clone(&self.ctx.clipboard))
                                    .width(150.0),
                            ),
                        ),
                    ],
                    8.0,
                    FlexAlign::Start,
                ));

                let ctx_sub = self.ctx.clone();
                let pat_s = self.pattern_url.clone();
                let ref_s = self.referer.clone();
                let usr_s = self.username.clone();
                let pwd_s = self.password.clone();
                let q_s = self.queue_id.clone();
                let ctx_cancel = self.ctx.clone();
                body.push(hstack(
                    vec![
                        subtle_button(d.cancel, move || {
                            ctx_cancel.update_state(|st| st.close_dialog());
                        }),
                        primary_button(b.enqueue_batch_btn, move || {
                            let Ok(urls) =
                                expand_batch_pattern(&pat_s.get().text, DEFAULT_MAX_BATCH_ITEMS)
                            else {
                                return;
                            };
                            if urls.is_empty() {
                                return;
                            }
                            let headers = build_request_headers(
                                "",
                                &ref_s.get().text,
                                &usr_s.get().text,
                                &pwd_s.get().text,
                            );
                            let referer = {
                                let r = ref_s.get().text.trim().to_string();
                                (!r.is_empty()).then_some(r)
                            };
                            let items = urls
                                .into_iter()
                                .map(|url| BatchDownloadItem {
                                    url,
                                    filename: None,
                                    headers: headers.clone(),
                                    referer: referer.clone(),
                                    cookies: None,
                                    user_agent: None,
                                    username: None,
                                    password: None,
                                    description: None,
                                })
                                .collect();
                            ctx_sub
                                .ipc
                                .send_and_refresh_tasks(MessageBody::BatchDownloadFiles {
                                    items,
                                    queue_id: Some(q_s.get()),
                                    category: None,
                                });
                            ctx_sub.update_state(|st| st.close_dialog());
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ));
            }
        }

        modal_overlay(b.dialog_title, 560.0, body)
    }
}
