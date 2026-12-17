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

    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";
    let layout_active = "p-3 rounded-(--radius) text-left border border-primary ring-1 ring-primary bg-primary/[0.07] flex flex-col gap-[5px] transition-colors";
    let layout_idle = "p-3 rounded-(--radius) text-left border border-border bg-card flex flex-col gap-[5px] transition-colors hover:bg-accent";
    let select_cls = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed";

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "grabber-step-2",
            // 3 Save Layout Mode Cards
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconFolder { size: 15 }
                        span { "{g.layout_heading}" }
                    }
                }
                div { class: "grid grid-cols-3 gap-2.5",
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::MirrorDirectory {
                            layout_active
                        } else {
                            layout_idle
                        },
                        "data-testid": "layout-card-mirror",
                        onclick: move |_| {
                            let mut d = draft.write();
                            d.layout_mode = GrabberLayoutMode::MirrorDirectory;
                            d.hide_duplicate_files = false;
                        },
                        span { class: "text-[12.5px] font-semibold text-foreground", "{g.layout_mirror_title}" }
                        span { class: "text-[11.5px] text-muted-foreground leading-[1.45]", "{g.layout_mirror_desc}" }
                    }
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::FlatDirectory {
                            layout_active
                        } else {
                            layout_idle
                        },
                        "data-testid": "layout-card-flat",
                        onclick: move |_| {
                            draft.write().layout_mode = GrabberLayoutMode::FlatDirectory;
                        },
                        span { class: "text-[12.5px] font-semibold text-foreground", "{g.layout_flat_title}" }
                        span { class: "text-[11.5px] text-muted-foreground leading-[1.45]", "{g.layout_flat_desc}" }
                    }
                    button {
                        r#type: "button",
                        class: if cfg.layout_mode == GrabberLayoutMode::ByCategory {
                            layout_active
                        } else {
                            layout_idle
                        },
                        "data-testid": "layout-card-category",
                        onclick: move |_| {
                            draft.write().layout_mode = GrabberLayoutMode::ByCategory;
                        },
                        span { class: "text-[12.5px] font-semibold text-foreground", "{g.layout_category_title}" }
                        span { class: "text-[11.5px] text-muted-foreground leading-[1.45]", "{g.layout_category_desc}" }
                    }
                }

                if cfg.layout_mode == GrabberLayoutMode::MirrorDirectory {
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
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
                        span { class: "text-[11px] text-muted-foreground", "{g.rewrite_offline_hint}" }
                    }
                }
            }

            // Target Directory & Queue Selection
            div { class: card_cls,
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.target_dir_label}" }
                        div { class: "flex items-center gap-1.5 w-full",
                            input {
                                class: "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num",
                                r#type: "text",
                                "data-testid": "input-grabber-target-dir",
                                value: "{current_dir}",
                                oninput: move |evt| draft.write().target_dir = evt.value(),
                            }
                            button {
                                r#type: "button",
                                class: "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed",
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

                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.target_queue_label}" }
                        select {
                            class: select_cls,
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
