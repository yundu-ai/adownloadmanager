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
        "crawling" => "adm-crawl-dot is-crawling",
        "completed" => "adm-crawl-dot is-completed",
        "stopped" => "adm-crawl-dot is-stopped",
        _ => "adm-crawl-dot",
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

    rsx! {
        div { class: "adm-grab-results", "data-testid": "grabber-results-workbench",
            // Live Top Stats & Actions Bar
            div { class: "adm-grab-results-bar", "data-testid": "grabber-results-bar",
                div { class: "adm-grab-stats",
                    span {
                        class: "adm-grab-stat-pill",
                        "data-testid": "grabber-crawl-state",
                        "data-crawl-state": "{project.state}",
                        span { class: "{dot_cls}" }
                        span { "{state_label}" }
                    }
                    span { class: "adm-grab-stat-pill num", "data-testid": "grabber-stat-pages",
                        "{g.stat_pages}: {project.pages_crawled}"
                    }
                    span { class: "adm-grab-stat-pill num", "data-testid": "grabber-stat-resources",
                        "{g.stat_resources}: {count_all}"
                    }
                    span { class: "adm-grab-stat-pill num", "data-testid": "grabber-stat-selected",
                        "{g.stat_selected}: {selected_count} ({format_bytes(selected_bytes)})"
                    }
                }

                div { class: "adm-grab-toolbar-group",
                    if is_crawling {
                        button {
                            r#type: "button",
                            class: "adm-btn adm-btn-subtle adm-btn-sm adm-btn-danger-ghost",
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
                            class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                            class: "adm-btn adm-btn-subtle adm-btn-sm",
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
            div { class: "adm-grab-toolbar", "data-testid": "grabber-results-toolbar",
                div { class: "adm-grab-toolbar-group",
                    div { class: "adm-grab-view-switch", "data-testid": "grabber-view-switcher",
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Tree { "adm-grab-view-btn is-active" } else { "adm-grab-view-btn" },
                            "data-testid": "btn-view-tree",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Tree,
                            IconTree { size: 13 }
                            span { "{g.view_tree}" }
                        }
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Flat { "adm-grab-view-btn is-active" } else { "adm-grab-view-btn" },
                            "data-testid": "btn-view-flat",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Flat,
                            IconList { size: 13 }
                            span { "{g.view_flat}" }
                        }
                        button {
                            r#type: "button",
                            class: if active_view == GrabberResultView::Thumbnails { "adm-grab-view-btn is-active" } else { "adm-grab-view-btn" },
                            "data-testid": "btn-view-thumbnails",
                            onclick: move |_| state.write().ui.grabber_result_view = GrabberResultView::Thumbnails,
                            IconGrid { size: 13 }
                            span { "{g.view_thumbs}" }
                        }
                    }

                    div { class: "adm-chip-group",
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
                                class: if cur_kind == kind { "adm-chip is-active" } else { "adm-chip" },
                                "data-testid": "{tid}",
                                onclick: move |_| kind_filter.set(kind),
                                "{label} ({cnt})"
                            }
                        }
                    }
                }

                div { class: "adm-grab-toolbar-group",
                    div { class: "adm-search adm-grab-search",
                        span { class: "adm-search-icon", IconSearch { size: 13 } }
                        input {
                            class: "adm-search-input",
                            r#type: "text",
                            "data-testid": "input-grabber-search",
                            placeholder: "{g.search_resources_placeholder}",
                            value: "{search_query}",
                            oninput: move |evt| search_query.set(evt.value()),
                        }
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-sel-clear",
                        onclick: move |_| selected_urls.write().clear(),
                        "{g.clear_sel_btn}"
                    }
                    button {
                        r#type: "button",
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                        class: "adm-btn adm-btn-primary adm-btn-sm",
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
            div { class: "adm-grab-results-body",
                if visible.is_empty() {
                    div { class: "adm-sched-empty", "data-testid": "grabber-results-empty",
                        IconPlay { size: 22 }
                        h3 { class: "adm-empty-title", "{g.empty_resources_title}" }
                        p { class: "adm-empty-sub", "{g.empty_resources_desc}" }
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
