//! Clipboard multi-link batch import modal.

use std::collections::HashSet;
use std::sync::Arc;

use adm_ipc::batch_io::extract_clipboard_entries;
use adm_ipc::{BatchDownloadItem, MessageBody};
use ironside_core::component::{
    BuildContext, ClipboardText, Component, Event, EventPropagation, WidgetNode,
};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Checkbox, Select, SelectOption, Switch, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{field_row, hstack, modal_overlay, muted_text, primary_button, subtle_button};

#[derive(Clone)]
pub struct ClipboardImportDialog {
    pub ctx: AppCtx,
    raw_text: Signal<TextEditor>,
    excluded_urls: Signal<HashSet<String>>,
    category: Signal<String>,
    queue_id: Signal<String>,
    start_now: Signal<bool>,
}

impl ClipboardImportDialog {
    pub fn new(ctx: AppCtx) -> Self {
        let initial = match ctx.clipboard.read_text() {
            ClipboardText::Ready(Some(t)) => t,
            _ => String::new(),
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
            raw_text: Signal::new(TextEditor::with_text(initial)),
            excluded_urls: Signal::new(HashSet::new()),
            category: Signal::new(String::new()),
            queue_id: Signal::new(default_q),
            start_now: Signal::new(true),
        }
    }
}

impl Component for ClipboardImportDialog {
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
        let entries = extract_clipboard_entries(&self.raw_text.get().text);
        let excluded = self.excluded_urls.get();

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

        let cb_read = Arc::clone(&self.ctx.clipboard);
        let raw_sig = self.raw_text.clone();
        let mut body = vec![
            hstack(
                vec![
                    subtle_button(d.clipboard_read_btn, move || {
                        if let ClipboardText::Ready(Some(t)) = cb_read.read_text() {
                            raw_sig.set(TextEditor::with_text(t));
                        }
                    }),
                    muted_text(format!("{}: {}", d.clipboard_preview_count, entries.len())),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            WidgetNode::component(
                TextInput::new(self.raw_text.clone())
                    .mode(TextInputMode::MultiLine)
                    .placeholder(d.clipboard_placeholder)
                    .clipboard(Arc::clone(&self.ctx.clipboard))
                    .width(480.0)
                    .height(80.0),
            ),
        ];

        if entries.is_empty() {
            body.push(muted_text(d.clipboard_empty_preview));
        } else {
            for entry in entries.iter().take(12) {
                let is_sel = !excluded.contains(&entry.url);
                let chk = Signal::new(is_sel);
                let ex_sig = self.excluded_urls.clone();
                let u = entry.url.clone();
                body.push(WidgetNode::component(
                    Checkbox::new(entry.url.clone(), chk).on_change(move |checked| {
                        let mut next = ex_sig.get();
                        if checked {
                            next.remove(&u);
                        } else {
                            next.insert(u.clone());
                        }
                        ex_sig.set(next);
                    }),
                ));
            }
        }

        body.push(hstack(
            vec![
                field_row(
                    d.category_label,
                    WidgetNode::component(
                        Select::new(cat_opts, self.category.clone()).width(160.0),
                    ),
                ),
                field_row(
                    d.queue_label,
                    WidgetNode::component(
                        Select::new(queue_opts, self.queue_id.clone()).width(160.0),
                    ),
                ),
                WidgetNode::component(Switch::new(d.start_now, self.start_now.clone())),
            ],
            10.0,
            FlexAlign::Start,
        ));

        let ctx_sub = self.ctx.clone();
        let raw_s = self.raw_text.clone();
        let ex_s = self.excluded_urls.clone();
        let cat_s = self.category.clone();
        let q_s = self.queue_id.clone();
        let start_s = self.start_now.clone();
        let ctx_cancel = self.ctx.clone();

        body.push(hstack(
            vec![
                subtle_button(d.cancel, move || {
                    ctx_cancel.update_state(|st| st.close_dialog());
                }),
                primary_button(d.clipboard_import_btn, move || {
                    let excluded = ex_s.get();
                    let raw = raw_s.get().text;
                    let cat = cat_s.get();
                    let category = (!cat.is_empty()).then_some(cat);
                    let queue_id = Some(q_s.get());
                    if excluded.is_empty() && !raw.trim().is_empty() {
                        ctx_sub
                            .ipc
                            .send_and_refresh_tasks(MessageBody::BatchImportClipboard {
                                text: raw,
                                queue_id,
                                category,
                                start_now: start_s.get(),
                            });
                        ctx_sub.update_state(|st| st.close_dialog());
                        return;
                    }
                    let items: Vec<BatchDownloadItem> = extract_clipboard_entries(&raw)
                        .into_iter()
                        .filter(|e| !excluded.contains(&e.url))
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
                    if items.is_empty() {
                        return;
                    }
                    ctx_sub
                        .ipc
                        .send_and_refresh_tasks(MessageBody::BatchDownloadFiles {
                            items,
                            queue_id,
                            category,
                        });
                    ctx_sub.update_state(|st| st.close_dialog());
                }),
            ],
            8.0,
            FlexAlign::End,
        ));

        modal_overlay(d.clipboard_title, 540.0, body)
    }
}
