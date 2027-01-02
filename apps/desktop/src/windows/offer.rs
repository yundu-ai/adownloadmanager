//! Independent always-on-top `Download Offer` confirmation OS child window (with inline
//! duplicate-URL resolution when a matching pending duplicate exists).

use std::sync::Arc;

use adm_desktop_core::format::format_bytes;
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::{ConflictPolicy, DuplicateUrlAction, MessageBody, OfferAction};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, divider, field_row, hstack, muted_text, primary_button,
    status_badge, subtle_button, title_text, vstack,
};

pub struct OfferWindow {
    pub ctx: AppCtx,
    pub offer_id: String,
    filename: Signal<TextEditor>,
    save_dir: Signal<TextEditor>,
    category: Signal<String>,
    queue_id: Signal<String>,
    conflict: Signal<String>,
    open_publish: Signal<bool>,
}

impl OfferWindow {
    pub fn new(ctx: AppCtx, offer_id: String) -> Self {
        let offer = ctx
            .state
            .get()
            .pending_offers
            .iter()
            .find(|o| o.offer_id == offer_id)
            .cloned();
        let (fname, dir, cat, qid, conf) = match offer {
            Some(o) => (
                o.filename,
                o.save_dir,
                o.category,
                o.queue_id,
                match o.conflict_policy {
                    ConflictPolicy::Overwrite => "overwrite",
                    ConflictPolicy::Skip => "skip",
                    ConflictPolicy::Ask => "ask",
                    ConflictPolicy::AutoRename => "auto_rename",
                },
            ),
            None => (
                String::new(),
                String::new(),
                String::new(),
                "main".into(),
                "auto_rename",
            ),
        };
        Self {
            ctx,
            offer_id,
            filename: Signal::new(TextEditor::with_text(fname)),
            save_dir: Signal::new(TextEditor::with_text(dir)),
            category: Signal::new(cat),
            queue_id: Signal::new(qid),
            conflict: Signal::new(conf.to_string()),
            open_publish: Signal::new(false),
        }
    }
}

impl Component for OfferWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let w = self.ctx.strings().windows;
        let d = self.ctx.strings().dialogs;
        let tokens = current_theme_tokens();

        let Some(offer) = st
            .pending_offers
            .iter()
            .find(|o| o.offer_id == self.offer_id)
            .cloned()
        else {
            return card(vec![muted_text(w.offer_missing)], 8.0);
        };

        let size_str = offer
            .file_size
            .map(format_bytes)
            .unwrap_or_else(|| w.offer_size_unknown.to_string());
        let range_str = match offer.supports_range {
            Some(true) => w.offer_resumable_yes,
            Some(false) => w.offer_resumable_no,
            None => w.offer_resumable_unknown,
        };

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
        let conflict_opts = vec![
            SelectOption::new("auto_rename", w.offer_conflict_auto_rename),
            SelectOption::new("overwrite", w.offer_conflict_overwrite),
            SelectOption::new("skip", w.offer_conflict_skip),
            SelectOption::new("ask", w.offer_conflict_ask),
        ];

        let mut rows = vec![
            hstack(
                vec![
                    title_text(w.offer_title, 15.0),
                    status_badge(format!("{size_str} · {range_str}"), tokens.accent_primary),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            muted_text(offer.url.clone()),
            divider(),
        ];

        // Inline duplicate banner when a matching pending duplicate exists.
        if let Some(dup) = st
            .pending_duplicates
            .iter()
            .find(|dup| dup.url == offer.url)
            .cloned()
        {
            let ipc_dup = self.ctx.ipc.clone();
            let pid = dup.pending_id.clone();
            let host_dup = self.ctx.host.clone();
            rows.push(card(
                vec![
                    body_text(w.offer_duplicate_banner),
                    muted_text(format!(
                        "{} → {}",
                        dup.existing_filename, dup.suggested_filename
                    )),
                    hstack(
                        vec![
                            subtle_button(d.duplicate_open_existing, {
                                let ipc = ipc_dup.clone();
                                let pid_c = pid.clone();
                                let host = host_dup.clone();
                                move || {
                                    ipc.send(MessageBody::ResolveDuplicateUrl {
                                        pending_id: pid_c.clone(),
                                        action: DuplicateUrlAction::OpenExisting,
                                    });
                                    (host.send_window_host_command)(
                                        WindowHostCommand::DismissDuplicate(pid_c.clone()),
                                    );
                                }
                            }),
                            primary_button(d.duplicate_as_new, move || {
                                ipc_dup.send(MessageBody::ResolveDuplicateUrl {
                                    pending_id: pid.clone(),
                                    action: DuplicateUrlAction::DownloadAsNew,
                                });
                                (host_dup.send_window_host_command)(
                                    WindowHostCommand::DismissDuplicate(pid.clone()),
                                );
                            }),
                        ],
                        6.0,
                        FlexAlign::End,
                    ),
                ],
                5.0,
            ));
        }

        if let Some(ref pf) = offer.prefetch_status {
            rows.push(muted_text(format!(
                "{}: {pf} ({})",
                w.offer_prefetch_label,
                format_bytes(offer.prefetched_bytes)
            )));
        }

        let host_pick = self.ctx.host.clone();
        let dir_pick = self.save_dir.clone();
        rows.push(field_row(
            d.filename_label,
            WidgetNode::component(
                TextInput::new(self.filename.clone())
                    .clipboard(Arc::clone(&self.ctx.clipboard))
                    .width(440.0),
            ),
        ));
        rows.push(field_row(
            d.save_dir_label,
            hstack(
                vec![
                    WidgetNode::component(
                        TextInput::new(self.save_dir.clone())
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(350.0),
                    ),
                    subtle_button(d.browse, move || {
                        if let Some(dir) = (host_pick.pick_folder)(d.save_dir_label) {
                            dir_pick.set(TextEditor::with_text(dir));
                        }
                    }),
                ],
                6.0,
                FlexAlign::Start,
            ),
        ));
        rows.push(hstack(
            vec![
                field_row(
                    d.category_label,
                    WidgetNode::component(
                        Select::new(cat_opts, self.category.clone()).width(140.0),
                    ),
                ),
                field_row(
                    d.queue_label,
                    WidgetNode::component(
                        Select::new(queue_opts, self.queue_id.clone()).width(140.0),
                    ),
                ),
                field_row(
                    w.offer_conflict_label,
                    WidgetNode::component(
                        Select::new(conflict_opts, self.conflict.clone()).width(140.0),
                    ),
                ),
            ],
            8.0,
            FlexAlign::Start,
        ));
        rows.push(WidgetNode::component(Switch::new(
            self.ctx.strings().creator.chk_open_publish_on_complete,
            self.open_publish.clone(),
        )));

        let respond = |action: OfferAction| {
            let c = self.ctx.clone();
            let oid = self.offer_id.clone();
            let fn_s = self.filename.clone();
            let dir_s = self.save_dir.clone();
            let cat_s = self.category.clone();
            let q_s = self.queue_id.clone();
            let conf_s = self.conflict.clone();
            let pub_s = self.open_publish.clone();
            move || {
                let policy = match conf_s.get().as_str() {
                    "overwrite" => ConflictPolicy::Overwrite,
                    "skip" => ConflictPolicy::Skip,
                    "ask" => ConflictPolicy::Ask,
                    _ => ConflictPolicy::AutoRename,
                };
                let fname = fn_s.get().text.trim().to_string();
                let dir = dir_s.get().text.trim().to_string();
                let cat = cat_s.get();
                c.ipc.send(MessageBody::RespondDownloadOffer {
                    offer_id: oid.clone(),
                    action,
                    filename: (!fname.is_empty()).then_some(fname),
                    category: (!cat.is_empty()).then_some(cat),
                    save_dir: (!dir.is_empty()).then_some(dir),
                    queue_id: Some(q_s.get()),
                    conflict_policy: Some(policy),
                    description: None,
                    expected_checksum: None,
                    open_publish_draft_on_complete: pub_s.get(),
                });
                c.update_state(|s| s.pending_offers.retain(|o| o.offer_id != oid));
                (c.host.close_child_window)(WindowKey::Offer(oid.clone()));
            }
        };

        rows.push(hstack(
            vec![
                danger_button(d.cancel, respond(OfferAction::Reject)),
                subtle_button(d.download_later, respond(OfferAction::DownloadLater)),
                primary_button(d.start_now, respond(OfferAction::StartNow)),
            ],
            8.0,
            FlexAlign::End,
        ));

        vstack(rows, 8.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            padding: Some(Insets::all(14.0)),
            overflow: Some(Overflow::Auto),
            background_color: Some(tokens.surface_canvas),
            ..Style::default()
        })
    }
}
