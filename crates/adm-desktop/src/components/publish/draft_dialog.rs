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

    rsx! {
        div { class: "adm-modal-backdrop", "data-testid": "publish-draft-dialog",
            div { class: "adm-modal adm-modal-lg",
                header { class: "adm-modal-header",
                    h3 { "{c.draft_title}" }
                    button {
                        class: "adm-mini-btn",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 14 }
                    }
                }

                div { class: "adm-modal-body",
                    // ADR-0003 Lossless Subtitle Boundary Notice
                    if has_sub_notice {
                        div { class: "adm-creator-notice", "data-testid": "draft-lossless-notice",
                            IconAlertTriangle { size: 14 }
                            span { " {notice_text}" }
                        }
                    }

                    // Video files (multi-P support + ordering)
                    div { class: "adm-field",
                        label { class: "adm-field-label", "{c.draft_files_label}" }
                        div { class: "adm-creator-lang-list",
                            for (idx, file) in media_files.read().iter().enumerate() {
                                {
                                    let total = media_files.read().len();
                                    let file_display = file.clone();
                                    rsx! {
                                        div { key: "mfile-{idx}-{file_display}", class: "adm-creator-lang-chip",
                                            span { class: "num", "P{idx + 1}: {file_display}" }
                                            div { class: "adm-creator-row",
                                                button {
                                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                        div { class: "adm-creator-row", style: "margin-top: 6px;",
                            input {
                                class: "adm-input",
                                style: "flex: 1;",
                                placeholder: "/path/to/video.mp4",
                                value: "{manual_file_input}",
                                oninput: move |evt| manual_file_input.set(evt.value()),
                            }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                                class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                    div { class: "adm-field",
                        label { class: "adm-field-label", "{c.draft_targets_label}" }
                        div { class: "adm-creator-row",
                            for acc in accounts.iter() {
                                {
                                    let aid = acc.id.clone();
                                    let checked = selected_accounts.read().contains(&aid);
                                    rsx! {
                                        label { key: "target-{aid}", class: "adm-creator-pill",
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-field-label", "{c.draft_title_label}" }
                            input {
                                class: "adm-input",
                                value: "{title}",
                                oninput: move |evt| title.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-field-label", "{c.draft_cover_label}" }
                            div { class: "adm-creator-row",
                                input {
                                    class: "adm-input",
                                    style: "flex: 1;",
                                    value: "{cover_path}",
                                    oninput: move |evt| cover_path.set(evt.value()),
                                }
                                button {
                                    class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                        section { class: "adm-settings-card", "data-testid": "draft-section-bilibili",
                            h4 { "{c.draft_bili_section}" }
                            div { class: "adm-form-grid-3",
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_tid_label}" }
                                    select {
                                        class: "adm-select",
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
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "Line" }
                                    select {
                                        class: "adm-select",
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
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_tags_label}" }
                                    input {
                                        class: "adm-input",
                                        value: "{bili_tags}",
                                        oninput: move |evt| bili_tags.set(evt.value()),
                                    }
                                }
                            }
                            div { class: "adm-creator-row",
                                button {
                                    class: if *bili_copyright.read() == 1 { "adm-chip is-active" } else { "adm-chip" },
                                    onclick: move |_| bili_copyright.set(1),
                                    "{c.draft_copyright_original}"
                                }
                                button {
                                    class: if *bili_copyright.read() == 2 { "adm-chip is-active" } else { "adm-chip" },
                                    onclick: move |_| bili_copyright.set(2),
                                    "{c.draft_copyright_reprint}"
                                }
                            }
                            if *bili_copyright.read() == 2 {
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_source_url_label}" }
                                    input {
                                        class: "adm-input",
                                        value: "{bili_source_url}",
                                        oninput: move |evt| bili_source_url.set(evt.value()),
                                    }
                                }
                            }
                            div { class: "adm-form-grid-2",
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_desc_label}" }
                                    input {
                                        class: "adm-input",
                                        value: "{bili_desc}",
                                        oninput: move |evt| bili_desc.set(evt.value()),
                                    }
                                }
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_dtime_label}" }
                                    input {
                                        class: "adm-input num",
                                        value: "{bili_dtime}",
                                        oninput: move |evt| bili_dtime.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }

                    // Douyin Section
                    if any_dy_selected {
                        section { class: "adm-settings-card", "data-testid": "draft-section-douyin",
                            h4 { "{c.draft_douyin_section}" }
                            div { class: "adm-form-grid-2",
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_hashtags_label}" }
                                    input {
                                        class: "adm-input",
                                        value: "{dy_hashtags}",
                                        oninput: move |evt| dy_hashtags.set(evt.value()),
                                    }
                                }
                                div { class: "adm-field",
                                    label { class: "adm-field-label", "{c.draft_desc_label}" }
                                    input {
                                        class: "adm-input",
                                        value: "{dy_desc}",
                                        oninput: move |evt| dy_desc.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }
                }

                footer { class: "adm-modal-footer",
                    button {
                        class: "adm-btn adm-btn-subtle",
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
                        class: "adm-btn adm-btn-primary",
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
