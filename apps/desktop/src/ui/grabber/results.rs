//! Grabber Results Workbench: stats/control bar, kind filter chips, search, Tree/Flat/Thumbnails
//! views, batch enqueue to Download Tasks, and offline mirror finalization.

use std::collections::HashSet;
use std::sync::Arc;

use adm_desktop_core::format::format_bytes;
use adm_desktop_core::helpers::grabber::{
    FlatSortColumn, FolderCheckState, FolderTreeNode, GrabberKindFilter, build_directory_tree,
    filter_resources, folder_check_state, should_show_finalize_mirror, sort_resources,
    toggle_folder_selection,
};
use adm_desktop_core::state::GrabberResultView;
use adm_ipc::{GrabberProjectStatusDto, GrabberResourceDto, MessageBody};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Checkbox, TextInput};

use crate::context::AppCtx;
use crate::ui::grabber::thumbnails::thumbnail_grid_node;
use crate::ui::kit::{
    body_text, card, hstack, muted_text, nav_item, primary_button, subtle_button, title_text,
    vstack,
};

#[derive(Clone)]
pub struct GrabberResultsState {
    pub kind_filter: Signal<GrabberKindFilter>,
    pub search: Signal<TextEditor>,
    pub selected_urls: Signal<HashSet<String>>,
    pub collapsed_folders: Signal<HashSet<String>>,
    pub sort_col: Signal<FlatSortColumn>,
    pub sort_asc: Signal<bool>,
}

impl GrabberResultsState {
    pub fn new() -> Self {
        Self {
            kind_filter: Signal::new(GrabberKindFilter::All),
            search: Signal::new(TextEditor::new()),
            selected_urls: Signal::new(HashSet::new()),
            collapsed_folders: Signal::new(HashSet::new()),
            sort_col: Signal::new(FlatSortColumn::Filename),
            sort_asc: Signal::new(true),
        }
    }
}

impl Default for GrabberResultsState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn results_node(
    ctx: &AppCtx,
    project: &GrabberProjectStatusDto,
    local: &GrabberResultsState,
) -> WidgetNode {
    let st = ctx.state.get();
    let g = ctx.strings().grabber;
    let active_view = st.ui.grabber_result_view;
    let kind = local.kind_filter.get();
    let query = local.search.get().text;
    let mut filtered = filter_resources(&project.resources, kind, &query);
    sort_resources(&mut filtered, local.sort_col.get(), local.sort_asc.get());

    let selected = local.selected_urls.get();
    let pid = project.config.project_id.clone();
    let is_crawling = project.state == "crawling";

    let mut ctrl_btns = vec![subtle_button(
        if is_crawling {
            g.stop_crawl_btn
        } else {
            g.rerun_crawl_btn
        },
        {
            let ipc = ctx.ipc.clone();
            let pid_c = pid.clone();
            move || {
                if is_crawling {
                    ipc.send(MessageBody::StopGrabberProject {
                        project_id: pid_c.clone(),
                    });
                } else {
                    ipc.send(MessageBody::StartGrabberProject {
                        project_id: pid_c.clone(),
                    });
                }
            }
        },
    )];

    if should_show_finalize_mirror(project) {
        let ipc_fin = ctx.ipc.clone();
        let pid_fin = pid.clone();
        ctrl_btns.push(subtle_button(g.finalize_mirror_btn, move || {
            ipc_fin.send(MessageBody::FinalizeGrabberMirror {
                project_id: pid_fin.clone(),
            });
        }));
    }

    let ipc_enq = ctx.ipc.clone();
    let pid_enq = pid.clone();
    let sel_enq = local.selected_urls.clone();
    let target_dir = project.config.target_dir.clone();
    let layout_mode = project.config.layout_mode;
    let queue_id = project.config.queue_id.clone();
    let enqueue_label = format!(
        "{} ({})",
        ctx.strings().batch_io.enqueue_batch_btn,
        selected.len()
    );
    ctrl_btns.push(primary_button(enqueue_label, move || {
        let urls: Vec<String> = sel_enq.get().into_iter().collect();
        if urls.is_empty() {
            return;
        }
        ipc_enq.send_and_refresh_tasks(MessageBody::EnqueueGrabberResources {
            project_id: pid_enq.clone(),
            resource_urls: urls,
            target_dir: (!target_dir.is_empty()).then_some(target_dir.clone()),
            layout_mode: Some(layout_mode),
            queue_id: Some(queue_id.clone()),
        });
    }));

    let header = card(
        vec![
            hstack(
                vec![
                    title_text(
                        format!(
                            "{} · {}: {} · {}: {} · {}: {}",
                            project.config.name,
                            g.stat_pages,
                            project.pages_crawled,
                            g.stat_resources,
                            project.resources.len(),
                            g.stat_selected,
                            selected.len()
                        ),
                        13.0,
                    ),
                    hstack(ctrl_btns, 6.0, FlexAlign::End),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            hstack(
                vec![
                    kind_chip(local, GrabberKindFilter::All, g.kind_all, kind),
                    kind_chip(local, GrabberKindFilter::Images, g.kind_images, kind),
                    kind_chip(local, GrabberKindFilter::Media, g.kind_media, kind),
                    kind_chip(local, GrabberKindFilter::Documents, g.kind_documents, kind),
                    kind_chip(local, GrabberKindFilter::Web, g.kind_web, kind),
                    WidgetNode::component(
                        TextInput::new(local.search.clone())
                            .placeholder(g.search_resources_placeholder)
                            .clipboard(Arc::clone(&ctx.clipboard))
                            .width(190.0),
                    ),
                ],
                6.0,
                FlexAlign::Start,
            ),
            hstack(
                vec![
                    view_btn(ctx, GrabberResultView::Tree, g.view_tree, active_view),
                    view_btn(ctx, GrabberResultView::Flat, g.view_flat, active_view),
                    view_btn(
                        ctx,
                        GrabberResultView::Thumbnails,
                        g.view_thumbs,
                        active_view,
                    ),
                    subtle_button(g.select_all_btn, {
                        let urls: Vec<String> = filtered.iter().map(|r| r.url.clone()).collect();
                        let s = local.selected_urls.clone();
                        move || {
                            let mut next = s.get();
                            next.extend(urls.iter().cloned());
                            s.set(next);
                        }
                    }),
                    subtle_button(g.clear_sel_btn, {
                        let s = local.selected_urls.clone();
                        move || s.set(HashSet::new())
                    }),
                ],
                6.0,
                FlexAlign::Start,
            ),
        ],
        8.0,
    );

    let view_body = match active_view {
        GrabberResultView::Tree => {
            tree_view_node(&filtered, &local.selected_urls, &local.collapsed_folders)
        }
        GrabberResultView::Flat => flat_view_node(
            &filtered,
            &local.selected_urls,
            &local.sort_col,
            &local.sort_asc,
        ),
        GrabberResultView::Thumbnails => thumbnail_grid_node(ctx, &filtered, &local.selected_urls),
    };

    vstack(vec![header, view_body], 10.0)
}

fn kind_chip(
    local: &GrabberResultsState,
    target: GrabberKindFilter,
    label: &'static str,
    current: GrabberKindFilter,
) -> WidgetNode {
    let s = local.kind_filter.clone();
    nav_item(label, current == target, move || s.set(target))
}

fn view_btn(
    ctx: &AppCtx,
    target: GrabberResultView,
    label: &'static str,
    current: GrabberResultView,
) -> WidgetNode {
    let c = ctx.clone();
    nav_item(label, current == target, move || {
        c.update_state(|s| s.ui.grabber_result_view = target);
    })
}

fn tree_view_node(
    resources: &[GrabberResourceDto],
    selected_urls: &Signal<HashSet<String>>,
    collapsed_folders: &Signal<HashSet<String>>,
) -> WidgetNode {
    let root = build_directory_tree(resources);
    let mut rows = Vec::new();
    collect_folder_rows(&root, 0, selected_urls, collapsed_folders, &mut rows);
    if rows.is_empty() {
        rows.push(muted_text("—"));
    }
    card(rows, 4.0)
}

fn collect_folder_rows(
    folder: &FolderTreeNode,
    depth: usize,
    selected_urls: &Signal<HashSet<String>>,
    collapsed_folders: &Signal<HashSet<String>>,
    out: &mut Vec<WidgetNode>,
) {
    if out.len() >= 100 {
        return;
    }
    let indent = "  ".repeat(depth);
    let selected = selected_urls.get();
    let is_collapsed = !folder.path.is_empty() && collapsed_folders.get().contains(&folder.path);
    if !folder.name.is_empty() {
        let state = folder_check_state(folder, &selected);
        let checked = Signal::new(state == FolderCheckState::Checked);
        let folder_clone = folder.clone();
        let sel_sig = selected_urls.clone();
        let mark = if state == FolderCheckState::Partial {
            " [-]"
        } else {
            ""
        };
        let col_sig = collapsed_folders.clone();
        let fpath = folder.path.clone();
        let arrow = if is_collapsed { "▸" } else { "▾" };
        out.push(hstack(
            vec![
                subtle_button(arrow, move || {
                    let mut next = col_sig.get();
                    if !next.remove(&fpath) {
                        next.insert(fpath.clone());
                    }
                    col_sig.set(next);
                }),
                WidgetNode::component(
                    Checkbox::new(format!("{indent}📁 {}{mark}", folder.name), checked).on_change(
                        move |_| {
                            let mut next = sel_sig.get();
                            toggle_folder_selection(&folder_clone, &mut next);
                            sel_sig.set(next);
                        },
                    ),
                ),
            ],
            4.0,
            FlexAlign::Start,
        ));
    }
    if is_collapsed {
        return;
    }
    for child in folder.subfolders.values() {
        collect_folder_rows(child, depth + 1, selected_urls, collapsed_folders, out);
    }
    for file in &folder.files {
        if out.len() >= 100 {
            break;
        }
        let checked = Signal::new(selected.contains(&file.url));
        let sel_sig = selected_urls.clone();
        let url = file.url.clone();
        let sz = file
            .size_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        out.push(WidgetNode::component(
            Checkbox::new(format!("{indent}  {} ({sz})", file.filename), checked).on_change(
                move |c| {
                    let mut next = sel_sig.get();
                    if c {
                        next.insert(url.clone());
                    } else {
                        next.remove(&url);
                    }
                    sel_sig.set(next);
                },
            ),
        ));
    }
}

fn flat_view_node(
    resources: &[GrabberResourceDto],
    selected_urls: &Signal<HashSet<String>>,
    sort_col: &Signal<FlatSortColumn>,
    sort_asc: &Signal<bool>,
) -> WidgetNode {
    let selected = selected_urls.get();
    let cur_col = sort_col.get();
    let cur_asc = sort_asc.get();
    let sort_btn = |col: FlatSortColumn, label: &'static str| {
        let sc = sort_col.clone();
        let sa = sort_asc.clone();
        let active = cur_col == col;
        let suffix = if active {
            if cur_asc { " ↑" } else { " ↓" }
        } else {
            ""
        };
        nav_item(format!("{label}{suffix}"), active, move || {
            if sc.get() == col {
                sa.set(!sa.get());
            } else {
                sc.set(col);
                sa.set(true);
            }
        })
    };
    let mut rows = vec![hstack(
        vec![
            sort_btn(FlatSortColumn::Filename, "Name"),
            sort_btn(FlatSortColumn::Kind, "Kind"),
            sort_btn(FlatSortColumn::Size, "Size"),
        ],
        6.0,
        FlexAlign::Start,
    )];
    for res in resources.iter().take(100) {
        let checked = Signal::new(selected.contains(&res.url));
        let sel_sig = selected_urls.clone();
        let url = res.url.clone();
        let sz = res
            .size_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        rows.push(hstack(
            vec![
                WidgetNode::component(Checkbox::new(res.filename.clone(), checked).on_change(
                    move |c| {
                        let mut next = sel_sig.get();
                        if c {
                            next.insert(url.clone());
                        } else {
                            next.remove(&url);
                        }
                        sel_sig.set(next);
                    },
                )),
                body_text(format!("{} · {sz}", res.resource_kind)),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        ));
    }
    if resources.is_empty() {
        rows.push(muted_text("—"));
    }
    card(rows, 4.0)
}
