use adm_ipc::{GrabberLayoutMode, GrabberProjectConfigDto};
use dioxus::prelude::*;
use std::path::Path;

use crate::i18n::tr;
use crate::icons::{IconFolder, IconFolderOpen};
use crate::state::DesktopState;
use crate::window_ops::pick_directory;

#[component]
pub fn StepSave(
    state: Signal<DesktopState>,
    mut draft: Signal<GrabberProjectConfigDto>,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let queues = snap.queues.clone();
    let default_download_dir = snap.settings.download_dir.clone();
    drop(snap);

    let g = tr(lang).grabber;
    let cfg = draft.read().clone();
    let current_dir = if cfg.target_dir.trim().is_empty() {
        default_download_dir.clone()
    } else {
        cfg.target_dir.clone()
    };

    rsx! {
        div { class: "adm-sched-form", "data-testid": "grabber-step-2",
            // 3 Save Layout Mode Cards
            div { class: "adm-sched-card",
                div { class: "adm-sched-card-head",
                    span { class: "adm-sched-card-title",
                        IconFolder { size: 15 }
                        span { "{g.layout_heading}" }
                    }
                }
                div { class: "adm-grab-layout-grid",
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::MirrorDirectory {
                            "adm-grab-layout-card is-active"
                        } else {
                            "adm-grab-layout-card"
                        },
                        "data-testid": "layout-card-mirror",
                        onclick: move |_| {
                            let mut d = draft.write();
                            d.layout_mode = GrabberLayoutMode::MirrorDirectory;
                            d.hide_duplicate_files = false;
                        },
                        span { class: "adm-grab-layout-title", "{g.layout_mirror_title}" }
                        span { class: "adm-grab-layout-desc", "{g.layout_mirror_desc}" }
                    }
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::FlatDirectory {
                            "adm-grab-layout-card is-active"
                        } else {
                            "adm-grab-layout-card"
                        },
                        "data-testid": "layout-card-flat",
                        onclick: move |_| {
                            draft.write().layout_mode = GrabberLayoutMode::FlatDirectory;
                        },
                        span { class: "adm-grab-layout-title", "{g.layout_flat_title}" }
                        span { class: "adm-grab-layout-desc", "{g.layout_flat_desc}" }
                    }
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::ByCategory {
                            "adm-grab-layout-card is-active"
                        } else {
                            "adm-grab-layout-card"
                        },
                        "data-testid": "layout-card-category",
                        onclick: move |_| {
                            draft.write().layout_mode = GrabberLayoutMode::ByCategory;
                        },
                        span { class: "adm-grab-layout-title", "{g.layout_category_title}" }
                        span { class: "adm-grab-layout-desc", "{g.layout_category_desc}" }
                    }
                }

                if cfg.layout_mode == GrabberLayoutMode::MirrorDirectory {
                    div { class: "adm-field",
                        label { class: "adm-check-label",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-rewrite-offline",
                                checked: cfg.rewrite_links_for_offline,
                                onchange: move |evt| {
                                    draft.write().rewrite_links_for_offline = evt.checked();
                                },
                            }
                            span { "{g.rewrite_offline_label}" }
                        }
                        span { class: "adm-field-hint", "{g.rewrite_offline_hint}" }
                    }
                }
            }

            // Target Directory & Queue Selection
            div { class: "adm-sched-card",
                div { class: "adm-form-grid-2",
                    div { class: "adm-field",
                        label { class: "adm-label", "{g.target_dir_label}" }
                        div { class: "adm-input-row",
                            input {
                                class: "adm-input num",
                                r#type: "text",
                                "data-testid": "input-grabber-target-dir",
                                value: "{current_dir}",
                                oninput: move |evt| draft.write().target_dir = evt.value(),
                            }
                            button {
                                r#type: "button",
                                class: "adm-btn adm-btn-subtle adm-btn-sm",
                                "data-testid": "btn-grabber-browse-dir",
                                onclick: move |_| {
                                    let initial = draft.read().target_dir.clone();
                                    let init_path = (!initial.trim().is_empty())
                                        .then(|| Path::new(&initial).to_path_buf());
                                    if let Some(picked) = pick_directory(init_path.as_deref()) {
                                        draft.write().target_dir = picked.display().to_string();
                                    }
                                },
                                IconFolderOpen { size: 13 }
                                span { "{g.browse_dir_btn}" }
                            }
                        }
                    }

                    div { class: "adm-field",
                        label { class: "adm-label", "{g.target_queue_label}" }
                        select {
                            class: "adm-select",
                            "data-testid": "select-grabber-queue",
                            value: "{cfg.queue_id}",
                            onchange: move |evt| draft.write().queue_id = evt.value(),
                            for q in queues.iter() {
                                option {
                                    key: "grab-q-{q.queue_id}",
                                    value: "{q.queue_id}",
                                    "{q.name}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
