//! Publish Draft modal supporting video & text-dynamic metadata editing, multi-account target
//! selection, local cover bitmap preview (`BitmapTextureRegistry`), and `SubmitPublishDraft`.

use std::collections::HashSet;
use std::sync::Arc;

use adm_desktop_core::state::PublishDraftSeed;
use adm_ipc::{
    BilibiliPublishMetadata, DouyinPublishMetadata, MessageBody, PublishContentKind,
    PublishPlatform, PublishTaskMetadata, PublishTaskTargetDraft, SubmitPublishDraftRequest,
};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::{FlexAlign, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Checkbox, NumberInput, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{field_row, hstack, modal_overlay, muted_text, primary_button, subtle_button};

#[derive(Clone)]
pub struct PublishDraftDialog {
    pub ctx: AppCtx,
    seed: PublishDraftSeed,
    title: Signal<TextEditor>,
    media_files: Signal<TextEditor>,
    cover_path: Signal<TextEditor>,
    tags: Signal<TextEditor>,
    description: Signal<TextEditor>,
    tid: Signal<f64>,
    hashtags: Signal<TextEditor>,
    selected_accounts: Signal<HashSet<String>>,
}

impl PublishDraftDialog {
    pub fn new(ctx: AppCtx, seed: PublishDraftSeed) -> Self {
        let default_selected: HashSet<String> = ctx
            .state
            .get()
            .creator
            .publish_accounts
            .iter()
            .filter(|a| a.is_default)
            .map(|a| a.id.clone())
            .collect();
        let files = seed.media_files.join("\n");
        Self {
            ctx,
            title: Signal::new(TextEditor::with_text(seed.title.clone())),
            media_files: Signal::new(TextEditor::with_text(files)),
            cover_path: Signal::new(TextEditor::new()),
            tags: Signal::new(TextEditor::with_text("ADM")),
            description: Signal::new(TextEditor::new()),
            tid: Signal::new(188.0),
            hashtags: Signal::new(TextEditor::new()),
            selected_accounts: Signal::new(default_selected),
            seed,
        }
    }
}

impl Component for PublishDraftDialog {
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
        let cs = self.ctx.strings().creator;
        let d = self.ctx.strings().dialogs;
        let sel = self.selected_accounts.get();

        let mut target_nodes = Vec::new();
        for acc in &st.creator.publish_accounts {
            let checked = Signal::new(sel.contains(&acc.id));
            let sel_sig = self.selected_accounts.clone();
            let aid = acc.id.clone();
            target_nodes.push(WidgetNode::component(
                Checkbox::new(
                    format!("{} ({})", acc.alias, acc.platform.as_str()),
                    checked,
                )
                .on_change(move |c| {
                    let mut next = sel_sig.get();
                    if c {
                        next.insert(aid.clone());
                    } else {
                        next.remove(&aid);
                    }
                    sel_sig.set(next);
                }),
            ));
        }

        let host_media = self.ctx.host.clone();
        let files_sig = self.media_files.clone();
        let host_cover = self.ctx.host.clone();
        let cover_sig = self.cover_path.clone();

        let mut body = vec![
            muted_text(cs.draft_lossless_notice),
            field_row(
                cs.draft_title_label,
                WidgetNode::component(
                    TextInput::new(self.title.clone())
                        .clipboard(Arc::clone(&self.ctx.clipboard))
                        .width(480.0),
                ),
            ),
            field_row(
                cs.draft_files_label,
                hstack(
                    vec![
                        WidgetNode::component(
                            TextInput::new(self.media_files.clone())
                                .mode(TextInputMode::MultiLine)
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(380.0)
                                .height(48.0),
                        ),
                        subtle_button(cs.draft_btn_add_files, move || {
                            if let Some(p) = (host_media.pick_open_file)(
                                cs.draft_btn_add_files,
                                "Video",
                                &["mp4", "mkv", "mov", "webm"],
                            ) {
                                let mut cur = files_sig.get().text;
                                if !cur.is_empty() {
                                    cur.push('\n');
                                }
                                cur.push_str(&p);
                                files_sig.set(TextEditor::with_text(cur));
                            }
                        }),
                    ],
                    6.0,
                    FlexAlign::Start,
                ),
            ),
            field_row(
                cs.draft_cover_label,
                hstack(
                    vec![
                        WidgetNode::component(
                            TextInput::new(self.cover_path.clone())
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(380.0),
                        ),
                        subtle_button(d.browse, move || {
                            if let Some(p) = (host_cover.pick_open_file)(
                                cs.draft_cover_label,
                                "Images",
                                &["png", "jpg", "jpeg"],
                            ) {
                                cover_sig.set(TextEditor::with_text(p));
                            }
                        }),
                    ],
                    6.0,
                    FlexAlign::Start,
                ),
            ),
        ];

        // Render real local cover PNG/JPEG preview when cover_path resolves to a valid bitmap.
        let cover_str = self.cover_path.get().text;
        if let Some(img_id) = self.ctx.ensure_local_bitmap(&cover_str) {
            body.push(
                WidgetNode::image_with_alt(img_id, "Cover Preview").with_style(Style {
                    width: Some(160.0),
                    height: Some(90.0),
                    ..Style::default()
                }),
            );
        }

        if !target_nodes.is_empty() {
            body.push(field_row(
                cs.draft_targets_label,
                hstack(target_nodes, 8.0, FlexAlign::Start),
            ));
        }

        body.push(hstack(
            vec![
                field_row(
                    cs.draft_tid_label,
                    WidgetNode::component(
                        NumberInput::new(self.tid.clone(), 1.0, 999.0)
                            .step(1.0)
                            .precision(0),
                    ),
                ),
                field_row(
                    cs.draft_tags_label,
                    WidgetNode::component(
                        TextInput::new(self.tags.clone())
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(190.0),
                    ),
                ),
                field_row(
                    cs.draft_hashtags_label,
                    WidgetNode::component(
                        TextInput::new(self.hashtags.clone())
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(160.0),
                    ),
                ),
            ],
            8.0,
            FlexAlign::Start,
        ));
        body.push(field_row(
            cs.draft_desc_label,
            WidgetNode::component(
                TextInput::new(self.description.clone())
                    .mode(TextInputMode::MultiLine)
                    .clipboard(Arc::clone(&self.ctx.clipboard))
                    .width(480.0)
                    .height(54.0),
            ),
        ));

        let build_submit = |confirm_start: bool| {
            let c = self.ctx.clone();
            let title_s = self.title.clone();
            let files_s = self.media_files.clone();
            let cov_s = self.cover_path.clone();
            let tags_s = self.tags.clone();
            let desc_s = self.description.clone();
            let tid_s = self.tid.clone();
            let hash_s = self.hashtags.clone();
            let sel_s = self.selected_accounts.clone();
            let src_id = self.seed.source_task_id.clone();
            let has_sub = self.seed.has_companion_subtitles;
            move || {
                let st_now = c.state.get();
                let chosen = sel_s.get();
                let targets: Vec<PublishTaskTargetDraft> = st_now
                    .creator
                    .publish_accounts
                    .iter()
                    .filter(|a| chosen.contains(&a.id))
                    .map(|a| PublishTaskTargetDraft {
                        platform: a.platform,
                        account_id: a.id.clone(),
                        adapter_override: None,
                        metadata: None,
                    })
                    .collect();
                let media_files: Vec<String> = files_s
                    .get()
                    .text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect();
                let kind = if media_files.is_empty() {
                    PublishContentKind::TextDynamic
                } else {
                    PublishContentKind::Video
                };
                let cover = {
                    let s = cov_s.get().text.trim().to_string();
                    (!s.is_empty()).then_some(s)
                };
                let desc = desc_s.get().text;
                let tags: Vec<String> = tags_s
                    .get()
                    .text
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                let hashtags: Vec<String> = hash_s
                    .get()
                    .text
                    .split([',', ' '])
                    .map(|s| s.trim().trim_start_matches('#'))
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();

                let metadata = PublishTaskMetadata {
                    bilibili: Some(BilibiliPublishMetadata {
                        tid: tid_s.get().max(1.0) as u32,
                        tags,
                        description: desc.clone(),
                        copyright: 1,
                        ..BilibiliPublishMetadata::default()
                    }),
                    douyin: Some(DouyinPublishMetadata {
                        hashtags,
                        description: desc.clone(),
                    }),
                    text_dynamic: (kind == PublishContentKind::TextDynamic).then_some(desc),
                    has_subtitle_notice: has_sub,
                };
                let _ = PublishPlatform::Bilibili;
                c.ipc
                    .send(MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
                        targets,
                        content_kind: kind,
                        source_task_id: src_id.clone(),
                        media_files,
                        cover_path: cover,
                        title: title_s.get().text.trim().to_string(),
                        default_metadata: metadata,
                        confirm_start,
                    }));
                c.ipc.send(MessageBody::ListPublishTasks);
                c.update_state(|s| s.close_dialog());
            }
        };

        let c_cancel = self.ctx.clone();
        body.push(hstack(
            vec![
                subtle_button(d.cancel, move || {
                    c_cancel.update_state(|s| s.close_dialog());
                }),
                subtle_button(cs.draft_btn_save_draft, build_submit(false)),
                primary_button(cs.draft_btn_confirm_publish, build_submit(true)),
            ],
            8.0,
            FlexAlign::End,
        ));

        modal_overlay(cs.draft_title, 540.0, body)
    }
}
