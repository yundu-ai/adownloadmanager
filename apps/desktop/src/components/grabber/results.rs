use adm_ipc::{GrabberProjectStatusDto, MessageBody};
use dioxus::prelude::*;
use std::collections::HashSet;

use crate::app::IpcHandle;
use crate::components::grabber::helpers::{
    filter_resources, matches_kind_filter, should_show_finalize_mirror, sort_resources,
    FlatSortColumn, GrabberKindFilter,
};
use crate::components::grabber::result_views::{GrabberFlatView, GrabberThumbnailGrid};
use crate::components::grabber::tree_view::GrabberTreeView;
use crate::format::format_bytes;
use crate::i18n::tr;
use crate::icons::{
    IconCheckCircle, IconDownload, IconGrid, IconList, IconPlay, IconRefresh, IconSearch,
    IconStop, IconTree,
};
use crate::state::{DesktopState, GrabberMode, GrabberResultView};

#[component]
pub fn GrabberResults(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    project: GrabberProjectStatusDto,
) -> Element {
    let mut selected_urls = use_signal(HashSet::<String>::new);
    let mut kind_filter = use_signal(|| GrabberKindFilter::All);
    let mut search_query = use_signal(String::new);
    let sort_col = use_signal(|| FlatSortColumn::Filename);
    let sort_asc = use_signal(|| true);

    let snap = state.read();
    let lang = snap.ui.language;
    let active_view = snap.ui.grabber_result_view;
    drop(snap);

    let g = tr(lang).grabber;
    let pid = project.config.project_id.clone();
    let is_crawling = project.state == "crawling";
    let show_finalize = should_show_finalize_mirror(&project);

    let state_label = match project.state.as_str() {
        "crawling" => g.state_crawling,
        "completed" => g.state_completed,
        "stopped" => g.state_stopped,
        _ => g.state_idle,
    };
    let dot_cls = match project.state.as_str() {
        "crawling" => "adm-crawl-dot is-crawling w-[7px] h-[7px] rounded-full shrink-0 bg-status-ok animate-pulse",
        "completed" => "adm-crawl-dot is-completed w-[7px] h-[7px] rounded-full shrink-0 bg-primary",
        "stopped" => "adm-crawl-dot is-stopped w-[7px] h-[7px] rounded-full shrink-0 bg-status-warn",
        _ => "adm-crawl-dot w-[7px] h-[7px] rounded-full shrink-0 bg-muted-foreground",
    };

    let count_all = project.resources.len();
    let count_images = project
        .resources
        .iter()
        .filter(|r| matches_kind_filter(r, GrabberKindFilter::Images))
        .count();
    let count_media = project
        .resources
        .iter()
        .filter(|r| matches_kind_filter(r, GrabberKindFilter::Media))
        .count();
    let count_docs = project
        .resources
        .iter()
        .filter(|r| matches_kind_filter(r, GrabberKindFilter::Documents))
        .count();
    let count_web = project
        .resources
        .iter()
        .filter(|r| matches_kind_filter(r, GrabberKindFilter::Web))
        .count();

    let cur_kind = *kind_filter.read();
    let cur_query = search_query.read().clone();
    let mut visible = filter_resources(&project.resources, cur_kind, &cur_query);
    sort_resources(&mut visible, *sort_col.read(), *sort_asc.read());

    let (selected_count, selected_bytes) = {
        let sel = selected_urls.read();
        let mut count = 0usize;
        let mut bytes = 0u64;
        for r in &project.resources {
            if sel.contains(&r.url) {
                count += 1;
                bytes = bytes.saturating_add(r.size_bytes.unwrap_or(0));
            }
        }
        (count, bytes)
    };

    let visible_urls_all: Vec<String> = visible.iter().map(|r| r.url.clone()).collect();
    let visible_urls_inv = visible_urls_all.clone();

    let pid_stop = pid.clone();
    let pid_rerun = pid.clone();
    let pid_fin = pid.clone();
    let pid_enq = pid.clone();
    let target_dir_enq = (!project.config.target_dir.trim().is_empty())
        .then(|| project.config.target_dir.clone());
    let layout_enq = Some(project.config.layout_mode);
    let queue_enq = Some(project.config.queue_id.clone());

    let ipc_stop = ipc.clone();
    let ipc_rerun = ipc.clone();
    let ipc_fin = ipc.clone();
    let ipc_enq = ipc.clone();

    let btn_sm = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_sm_danger = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-status-danger text-xs font-medium whitespace-nowrap transition-colors hover:bg-danger-soft hover:border-status-danger/35 disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_sm_primary = "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-primary bg-primary text-primary-foreground text-xs font-semibold whitespace-nowrap transition-colors hover:brightness-95 disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_xs = "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let view_btn_active = "inline-flex items-center gap-[5px] h-7 px-2.5 border-0 bg-primary text-primary-foreground text-xs font-semibold transition-colors";
    let view_btn_idle = "inline-flex items-center gap-[5px] h-7 px-2.5 border-0 bg-transparent text-muted-foreground text-xs transition-colors hover:text-foreground";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";
    let stat_pill = "inline-flex items-center gap-[5px] h-6 px-[9px] rounded-full bg-card text-[11.5px] border border-border";
    let stat_pill_num = "inline-flex items-center gap-[5px] h-6 px-[9px] rounded-full bg-card text-[11.5px] border border-border num";

    rsx! {
        div { class: "flex-1 min-h-0 flex flex-col rounded-lg border border-border bg-card overflow-hidden", "data-testid": "grabber-results-workbench",
            // Live Top Stats & Actions Bar
            div { class: "shrink-0 flex items-center justify-between gap-2.5 px-3.5 py-2.5 bg-sidebar border-b border-border flex-wrap", "data-testid": "grabber-results-bar",
                div { class: "inline-flex items-center gap-2 flex-wrap",
                    span {
                        class: stat_pill,
                        "data-testid": "grabber-crawl-state",
                        "data-crawl-state": "{project.state}",
                        span { class: "{dot_cls}" }
                        span { "{state_label}" }
                    }
                    span { class: stat_pill_num, "data-testid": "grabber-stat-pages",
                        "{g.stat_pages}: {project.pages_crawled}"
                    }
                    span { class: stat_pill_num, "data-testid": "grabber-stat-resources",
                        "{g.stat_resources}: {count_all}"
                    }
                    span { class: stat_pill_num, "data-testid": "grabber-stat-selected",
                        "{g.stat_selected}: {selected_count} ({format_bytes(selected_bytes)})"
                    }
                }

                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    if is_crawling {
                        button {
                            r#type: "button",
                            class: btn_sm_danger,
                            "data-testid": "btn-grabber-stop",
                            onclick: move |_| {
                                ipc_stop.send(MessageBody::StopGrabberProject {
                                    project_id: pid_stop.clone(),
                                });
                            },
                            IconStop { size: 12 }
                            span { "{g.stop_crawl_btn}" }
                        }
                    } else {
                        button {
                            r#type: "button",
                            class: btn_sm,
                            "data-testid": "btn-grabber-rerun",
                            onclick: move |_| {
                                selected_urls.write().clear();
                                ipc_rerun.send(MessageBody::StartGrabberProject {
                                    project_id: pid_rerun.clone(),
                                });
                            },
                            IconRefresh { size: 13 }
                            span { "{g.rerun_crawl_btn}" }
                        }
                    }

                    for step_n in 1u8..=4 {
                        button {
                            key: "back-s-{step_n}",
                            r#type: "button",
                            class: btn_xs,
                            "data-testid": "btn-back-step-{step_n}",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.ui.grabber_mode = GrabberMode::Wizard;
                                st.ui.grabber_step = step_n;
                            },
                            "{g.back_to_step} {step_n}"
                        }
                    }

                    if show_finalize {
                        button {
                            r#type: "button",
                            class: btn_sm,
                            "data-testid": "btn-finalize-mirror",
                            onclick: move |_| {
                                let ipc_f = ipc_fin.clone();
                                let p_f = pid_fin.clone();
                                spawn(async move {
                                    match ipc_f
                                        .request(MessageBody::FinalizeGrabberMirror {
                                            project_id: p_f,
                                        })
                                        .await
                                    {
                                        Ok(MessageBody::Ack { message, .. }) => {
                                            state.write().ui.transient_notice = Some(
                                                message.unwrap_or_else(|| {
                                                    g.finalize_mirror_done.to_string()
                                                }),
                                            );
                                        }
                                        Ok(MessageBody::Error { message, .. }) => {
                                            state.write().ui.transient_notice = Some(message);
                                        }
                                        Err(err) => {
                                            state.write().ui.transient_notice = Some(err);
                                        }
                                        _ => {}
                                    }
                                });
                            },
                            IconCheckCircle { size: 13 }
                            span { "{g.finalize_mirror_btn}" }
                        }
                    }
                }
            }

            // View Switcher, Kind Chips, Search & Enqueue Toolbar
            div { class: "shrink-0 flex items-center justify-between gap-2.5 px-3.5 py-2 bg-background border-b border-border flex-wrap", "data-testid": "grabber-results-toolbar",
                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    div { class: "inline-flex rounded-(--radius) overflow-hidden border border-border bg-sidebar", "data-testid": "grabber-view-switcher",
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Tree { view_btn_active } else { view_btn_idle },
                            "data-testid": "btn-view-tree",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Tree,
                            IconTree { size: 13 }
                            span { "{g.view_tree}" }
                        }
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Flat { view_btn_active } else { view_btn_idle },
                            "data-testid": "btn-view-flat",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Flat,
                            IconList { size: 13 }
                            span { "{g.view_flat}" }
                        }
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Thumbnails { view_btn_active } else { view_btn_idle },
                            "data-testid": "btn-view-thumbnails",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Thumbnails,
                            IconGrid { size: 13 }
                            span { "{g.view_thumbs}" }
                        }
                    }

                    div { class: "flex flex-wrap gap-1.5",
                        for (kind, label, cnt, tid) in [
                            (GrabberKindFilter::All, g.kind_all, count_all, "chip-kind-all"),
                            (GrabberKindFilter::Images, g.kind_images, count_images, "chip-kind-images"),
                            (GrabberKindFilter::Media, g.kind_media, count_media, "chip-kind-media"),
                            (GrabberKindFilter::Documents, g.kind_documents, count_docs, "chip-kind-documents"),
                            (GrabberKindFilter::Web, g.kind_web, count_web, "chip-kind-web"),
                        ] {
                            button {
                                key: "{tid}",
                                r#type: "button",
                                class: if cur_kind == kind { chip_active } else { chip_idle },
                                "data-testid": "{tid}",
                                onclick: move |_| kind_filter.set(kind),
                                "{label} ({cnt})"
                            }
                        }
                    }
                }

                div { class: "inline-flex items-center gap-[7px] flex-wrap",
                    div { class: "relative flex items-center h-7 w-[210px] rounded-(--radius) border border-input bg-background pl-2.5 pr-2 gap-[7px] transition-colors focus-within:border-primary focus-within:ring-2 focus-within:ring-accent-soft",
                        span { class: "text-muted-foreground inline-flex shrink-0", IconSearch { size: 13 } }
                        input {
                            class: "flex-1 min-w-0 border-0 outline-none bg-transparent text-[12.5px] placeholder:text-muted-foreground",
                            r#type: "text",
                            "data-testid": "input-grabber-search",
                            placeholder: "{g.search_resources_placeholder}",
                            value: "{search_query}",
                            oninput: move |evt| search_query.set(evt.value()),
                        }
                    }
                    button {
                        r#type: "button",
                        class: btn_xs,
                        "data-testid": "btn-sel-all",
                        onclick: move |_| {
                            let mut sel = selected_urls.write();
                            for u in visible_urls_all.iter() {
                                sel.insert(u.clone());
                            }
                        },
                        "{g.select_all_btn}"
                    }
                    button {
                        r#type: "button",
                        class: btn_xs,
                        "data-testid": "btn-sel-clear",
                        onclick: move |_| selected_urls.write().clear(),
                        "{g.clear_sel_btn}"
                    }
                    button {
                        r#type: "button",
                        class: btn_xs,
                        "data-testid": "btn-sel-invert",
                        onclick: move |_| {
                            let mut sel = selected_urls.write();
                            for u in visible_urls_inv.iter() {
                                if !sel.remove(u) {
                                    sel.insert(u.clone());
                                }
                            }
                        },
                        "{g.invert_sel_btn}"
                    }
                    button {
                        r#type: "button",
                        class: btn_sm_primary,
                        disabled: selected_count == 0,
                        "data-testid": "btn-enqueue-selected",
                        onclick: move |_| {
                            let urls: Vec<String> = selected_urls.read().iter().cloned().collect();
                            if urls.is_empty() {
                                return;
                            }
                            let count = urls.len();
                            ipc_enq.send_and_refresh_tasks(MessageBody::EnqueueGrabberResources {
                                project_id: pid_enq.clone(),
                                resource_urls: urls,
                                target_dir: target_dir_enq.clone(),
                                layout_mode: layout_enq,
                                queue_id: queue_enq.clone(),
                            });
                            state.write().ui.transient_notice =
                                Some(format!("{}: {count}", g.enqueued_notice_prefix));
                        },
                        IconDownload { size: 13 }
                        span { "{g.enqueue_selected_btn} ({selected_count})" }
                    }
                }
            }

            // Results Viewport
            div { class: "flex-1 min-h-0 overflow-auto",
                if visible.is_empty() {
                    div { class: "py-11 px-6 flex flex-col items-center justify-center gap-2 text-center", "data-testid": "grabber-results-empty",
                        IconPlay { size: 22 }
                        h3 { class: "m-0 text-[15px] font-semibold", "{g.empty_resources_title}" }
                        p { class: "m-0 max-w-[380px] text-[12.5px] text-muted-foreground", "{g.empty_resources_desc}" }
                    }
                } else {
                    match active_view {
                        GrabberResultView::Tree => rsx! {
                            GrabberTreeView {
                                resources: visible,
                                selected_urls,
                                lang,
                            }
                        },
                        GrabberResultView::Flat => rsx! {
                            GrabberFlatView {
                                resources: visible,
                                selected_urls,
                                sort_col,
                                sort_asc,
                                lang,
                            }
                        },
                        GrabberResultView::Thumbnails => rsx! {
                            GrabberThumbnailGrid {
                                resources: visible,
                                selected_urls,
                            }
                        },
                    }
                }
            }
        }
    }
}
