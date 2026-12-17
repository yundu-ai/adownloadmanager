use adm_ipc::{
    BilibiliPublishMetadata, DouyinPublishMetadata, MessageBody, PublishContentKind,
    PublishPlatform, PublishTaskMetadata, PublishTaskTargetDraft, SubmitPublishDraftRequest,
};
use dioxus::prelude::*;
use std::collections::HashSet;
use std::path::Path;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconFolder, IconPlus, IconX};
use crate::state::creator::{detect_sidecar_subtitles, PublishDraftSeed};
use crate::state::{ActiveView, DesktopState};
use crate::window_ops::pick_open_file;

#[component]
pub fn PublishDraftDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    seed: PublishDraftSeed,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let accounts = snap.creator.publish_accounts.clone();
    drop(snap);

    let c = tr(lang).creator;

    let mut media_files = use_signal(|| seed.media_files.clone());
    let mut manual_file_input = use_signal(String::new);
    let mut selected_accounts = use_signal(|| {
        accounts
            .iter()
            .filter(|a| a.is_default)
            .map(|a| a.id.clone())
            .collect::<HashSet<String>>()
    });
    let mut title = use_signal(|| seed.title.clone());
    let mut cover_path = use_signal(String::new);

    // Bilibili fields
    let mut bili_tid = use_signal(|| "188".to_string());
    let mut bili_tags = use_signal(String::new);
    let mut bili_desc = use_signal(String::new);
    let mut bili_copyright = use_signal(|| {
        if seed.source_url.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            2u8
        } else {
            1u8
        }
    });
    let mut bili_source_url = use_signal(|| seed.source_url.clone().unwrap_or_default());
    let mut bili_dtime = use_signal(String::new);
    let mut bili_line = use_signal(String::new);

    // Douyin fields
    let mut dy_hashtags = use_signal(String::new);
    let mut dy_desc = use_signal(String::new);

    let has_sub_notice = seed.has_companion_subtitles
        || media_files
            .read()
            .iter()
            .any(|p| detect_sidecar_subtitles(Path::new(p)));
    let notice_text = seed
        .subtitle_lossless_notice
        .clone()
        .unwrap_or_else(|| c.draft_lossless_notice.to_string());

    let any_bili_selected = accounts.iter().any(|a| {
        a.platform == PublishPlatform::Bilibili && selected_accounts.read().contains(&a.id)
    });
    let any_dy_selected = accounts.iter().any(|a| {
        a.platform == PublishPlatform::Douyin && selected_accounts.read().contains(&a.id)
    });

    let can_submit = !media_files.read().is_empty() && !selected_accounts.read().is_empty();
    let source_task_id = seed.source_task_id.clone();

    let build_submit_req = {
        let accounts_for_submit = accounts.clone();
        let source_task_id = source_task_id.clone();
        move |confirm_start: bool| -> SubmitPublishDraftRequest {
            let sel = selected_accounts.read();
            let targets: Vec<PublishTaskTargetDraft> = accounts_for_submit
                .iter()
                .filter(|a| sel.contains(&a.id))
                .map(|a| PublishTaskTargetDraft {
                    platform: a.platform,
                    account_id: a.id.clone(),
                    adapter_override: None,
                    metadata: None,
                })
                .collect();
            let tags: Vec<String> = bili_tags
                .read()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let hashtags: Vec<String> = dy_hashtags
                .read()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let tid_val = bili_tid.read().trim().parse::<u32>().unwrap_or(188);
            let dtime_val = bili_dtime.read().trim().parse::<i64>().ok();
            let src_opt = {
                let s = bili_source_url.read().trim().to_string();
                (!s.is_empty()).then_some(s)
            };
            let cover_opt = {
                let s = cover_path.read().trim().to_string();
                (!s.is_empty()).then_some(s)
            };
            SubmitPublishDraftRequest {
                targets,
                content_kind: PublishContentKind::Video,
                source_task_id: source_task_id.clone(),
                media_files: media_files.read().clone(),
                cover_path: cover_opt,
                title: title.read().trim().to_string(),
                default_metadata: PublishTaskMetadata {
                    bilibili: Some(BilibiliPublishMetadata {
                        tid: tid_val,
                        tags,
                        description: bili_desc.read().clone(),
                        copyright: *bili_copyright.read(),
                        source_url: src_opt,
                        dtime: dtime_val,
                        upload_line: {
                            let l = bili_line.read().trim().to_string();
                            (!l.is_empty()).then_some(l)
                        },
                        dynamic_text: None,
                    }),
                    douyin: Some(DouyinPublishMetadata {
                        hashtags,
                        description: dy_desc.read().clone(),
                    }),
                    text_dynamic: None,
                    has_subtitle_notice: has_sub_notice,
                },
                confirm_start,
            }
        }
    };

    let ipc_draft = ipc.clone();
    let ipc_confirm = ipc.clone();
    let build_for_draft = build_submit_req.clone();

    let input_cls = "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20";
    let btn_subtle_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50";
    let chip_active = "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors";
    let chip_idle = "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent";

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "publish-draft-dialog",
            div { class: "flex max-h-[calc(100vh-44px)] w-full max-w-[640px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                header { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 text-[14.5px] font-semibold", "{c.draft_title}" }
                    button {
                        class: "inline-flex h-[26px] w-[26px] items-center justify-center rounded-md border border-border bg-card p-0 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-45",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 14 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    // ADR-0003 Lossless Subtitle Boundary Notice
                    if has_sub_notice {
                        div { class: "flex items-center gap-1.5 rounded-md border border-status-warn/40 bg-warning-soft px-2.5 py-2 text-xs text-foreground", "data-testid": "draft-lossless-notice",
                            IconAlertTriangle { size: 14 }
                            span { " {notice_text}" }
                        }
                    }

                    // Video files (multi-P support + ordering)
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_files_label}" }
                        div { class: "flex flex-col gap-1.5",
                            for (idx, file) in media_files.read().iter().enumerate() {
                                {
                                    let total = media_files.read().len();
                                    let file_display = file.clone();
                                    rsx! {
                                        div { key: "mfile-{idx}-{file_display}", class: "flex items-center justify-between gap-2 rounded-md border border-border bg-muted/50 px-2.5 py-1.5",
                                            span { class: "min-w-0 flex-1 truncate num", "P{idx + 1}: {file_display}" }
                                            div { class: "flex flex-wrap items-center gap-2",
                                                button {
                                                    class: btn_subtle_xs,
                                                    disabled: idx == 0,
                                                    onclick: move |_| {
                                                        let mut list = media_files.write();
                                                        if idx > 0 && idx < list.len() {
                                                            list.swap(idx, idx - 1);
                                                        }
                                                    },
                                                    "↑"
                                                }
                                                button {
                                                    class: btn_subtle_xs,
                                                    disabled: idx + 1 >= total,
                                                    onclick: move |_| {
                                                        let mut list = media_files.write();
                                                        if idx + 1 < list.len() {
                                                            list.swap(idx, idx + 1);
                                                        }
                                                    },
                                                    "↓"
                                                }
                                                button {
                                                    class: btn_subtle_xs,
                                                    onclick: move |_| {
                                                        let mut list = media_files.write();
                                                        if idx < list.len() {
                                                            list.remove(idx);
                                                        }
                                                    },
                                                    IconX { size: 11 }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "flex flex-wrap items-center gap-2", style: "margin-top: 6px;",
                            input {
                                class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                style: "flex: 1;",
                                placeholder: "/path/to/video.mp4",
                                value: "{manual_file_input}",
                                oninput: move |evt| manual_file_input.set(evt.value()),
                            }
                            button {
                                class: btn_subtle_xs,
                                onclick: move |_| {
                                    let p = manual_file_input.read().trim().to_string();
                                    if !p.is_empty() {
                                        media_files.write().push(p);
                                        manual_file_input.set(String::new());
                                    }
                                },
                                IconPlus { size: 12 }
                            }
                            button {
                                class: btn_subtle_xs,
                                onclick: move |_| {
                                    if let Some(paths) = rfd::FileDialog::new()
                                        .add_filter("Video", &["mp4", "mkv", "flv", "mov", "webm"])
                                        .pick_files()
                                    {
                                        let mut list = media_files.write();
                                        for p in paths {
                                            list.push(p.display().to_string());
                                        }
                                    }
                                },
                                IconFolder { size: 12 }
                                span { "{c.draft_btn_add_files}" }
                            }
                        }
                    }

                    // Target platforms & multi-account checkboxes
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_targets_label}" }
                        div { class: "flex flex-wrap items-center gap-2",
                            for acc in accounts.iter() {
                                {
                                    let aid = acc.id.clone();
                                    let checked = selected_accounts.read().contains(&aid);
                                    rsx! {
                                        label { key: "target-{aid}", class: "inline-flex cursor-pointer items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground",
                                            input {
                                                r#type: "checkbox",
                                                checked,
                                                onchange: move |evt| {
                                                    let mut set = selected_accounts.write();
                                                    if evt.checked() {
                                                        set.insert(aid.clone());
                                                    } else {
                                                        set.remove(&aid);
                                                    }
                                                },
                                            }
                                            span { " [{acc.platform.as_str()}] {acc.alias}" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Common Title + Cover
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_title_label}" }
                            input {
                                class: input_cls,
                                value: "{title}",
                                oninput: move |evt| title.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_cover_label}" }
                            div { class: "flex flex-wrap items-center gap-2",
                                input {
                                    class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                    style: "flex: 1;",
                                    value: "{cover_path}",
                                    oninput: move |evt| cover_path.set(evt.value()),
                                }
                                button {
                                    class: btn_subtle_xs,
                                    onclick: move |_| {
                                        if let Some(p) = pick_open_file("Select cover", "Images", &["jpg", "jpeg", "png", "webp"]) {
                                            cover_path.set(p.display().to_string());
                                        }
                                    },
                                    IconFolder { size: 12 }
                                }
                            }
                        }
                    }

                    // Bilibili Section
                    if any_bili_selected {
                        section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground", "data-testid": "draft-section-bilibili",
                            h4 { class: "m-0 text-[13px] font-semibold", "{c.draft_bili_section}" }
                            div { class: "grid grid-cols-3 gap-2.5",
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_tid_label}" }
                                    select {
                                        class: input_cls,
                                        "data-testid": "select-bili-tid",
                                        value: "{bili_tid}",
                                        onchange: move |evt| bili_tid.set(evt.value()),
                                        option { value: "188", "科技 (188)" }
                                        option { value: "36", "知识 (36)" }
                                        option { value: "95", "数码 (95)" }
                                        option { value: "17", "游戏 (17)" }
                                        option { value: "160", "生活 (160)" }
                                        option { value: "1", "动画 (1)" }
                                        option { value: "3", "音乐 (3)" }
                                        option { value: "5", "娱乐 (5)" }
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "Line" }
                                    select {
                                        class: input_cls,
                                        value: "{bili_line}",
                                        onchange: move |evt| bili_line.set(evt.value()),
                                        option { value: "", "auto" }
                                        option { value: "bda2", "bda2" }
                                        option { value: "ws", "ws" }
                                        option { value: "qn", "qn" }
                                        option { value: "tx", "tx" }
                                        option { value: "alia", "alia" }
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_tags_label}" }
                                    input {
                                        class: input_cls,
                                        value: "{bili_tags}",
                                        oninput: move |evt| bili_tags.set(evt.value()),
                                    }
                                }
                            }
                            div { class: "flex flex-wrap items-center gap-2",
                                button {
                                    class: if *bili_copyright.read() == 1 { chip_active } else { chip_idle },
                                    onclick: move |_| bili_copyright.set(1),
                                    "{c.draft_copyright_original}"
                                }
                                button {
                                    class: if *bili_copyright.read() == 2 { chip_active } else { chip_idle },
                                    onclick: move |_| bili_copyright.set(2),
                                    "{c.draft_copyright_reprint}"
                                }
                            }
                            if *bili_copyright.read() == 2 {
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_source_url_label}" }
                                    input {
                                        class: input_cls,
                                        value: "{bili_source_url}",
                                        oninput: move |evt| bili_source_url.set(evt.value()),
                                    }
                                }
                            }
                            div { class: "grid grid-cols-2 gap-2.5",
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_desc_label}" }
                                    input {
                                        class: input_cls,
                                        value: "{bili_desc}",
                                        oninput: move |evt| bili_desc.set(evt.value()),
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_dtime_label}" }
                                    input {
                                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                                        value: "{bili_dtime}",
                                        oninput: move |evt| bili_dtime.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }

                    // Douyin Section
                    if any_dy_selected {
                        section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground", "data-testid": "draft-section-douyin",
                            h4 { class: "m-0 text-[13px] font-semibold", "{c.draft_douyin_section}" }
                            div { class: "grid grid-cols-2 gap-2.5",
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_hashtags_label}" }
                                    input {
                                        class: input_cls,
                                        value: "{dy_hashtags}",
                                        oninput: move |evt| dy_hashtags.set(evt.value()),
                                    }
                                }
                                div { class: "flex min-w-0 flex-col gap-1.5",
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.draft_desc_label}" }
                                    input {
                                        class: input_cls,
                                        value: "{dy_desc}",
                                        oninput: move |evt| dy_desc.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }
                }

                footer { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: !can_submit,
                        "data-testid": "btn-save-publish-draft",
                        onclick: move |_| {
                            ipc_draft.send(MessageBody::SubmitPublishDraft(build_for_draft(false)));
                            let mut st = state.write();
                            st.close_dialog();
                            st.ui.active_view = ActiveView::Publish;
                        },
                        "{c.draft_btn_save_draft}"
                    }
                    button {
                        class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                        disabled: !can_submit,
                        "data-testid": "btn-confirm-publish",
                        onclick: move |_| {
                            ipc_confirm.send(MessageBody::SubmitPublishDraft(build_submit_req(true)));
                            let mut st = state.write();
                            st.close_dialog();
                            st.ui.active_view = ActiveView::Publish;
                        },
                        "{c.draft_btn_confirm_publish}"
                    }
                }
            }
        }
    }
}
