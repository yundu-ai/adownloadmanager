use adm_ipc::GrabberResourceDto;
use dioxus::prelude::*;
use std::collections::HashSet;

use crate::components::grabber::helpers::{
    build_directory_tree, collect_subtree_urls, folder_check_state, toggle_folder_selection,
    FolderCheckState, FolderTreeNode,
};
use crate::format::format_bytes;
use crate::i18n::{tr, Language};
use crate::icons::{IconChevronDown, IconChevronRight, IconFolder, IconFolderOpen};

#[component]
pub fn GrabberTreeView(
    resources: Vec<GrabberResourceDto>,
    selected_urls: Signal<HashSet<String>>,
    lang: Language,
) -> Element {
    let collapsed = use_signal(HashSet::<String>::new);
    let root = build_directory_tree(&resources);
    let g = tr(lang).grabber;

    rsx! {
        div { class: "adm-grab-tree", "data-testid": "grabber-view-tree",
            FolderBranch {
                node: root,
                depth: 0,
                display_name: g.root_folder_label.to_string(),
                selected_urls,
                collapsed,
            }
        }
    }
}

#[component]
fn FolderBranch(
    node: FolderTreeNode,
    depth: usize,
    display_name: String,
    mut selected_urls: Signal<HashSet<String>>,
    mut collapsed: Signal<HashSet<String>>,
) -> Element {
    let path_key = node.path.clone();
    let is_collapsed = collapsed.read().contains(&path_key);
    let check_state = {
        let sel = selected_urls.read();
        folder_check_state(&node, &sel)
    };
    let total_files = collect_subtree_urls(&node).len();
    let indent_px = depth * 18;

    let (chk_cls, chk_glyph, chk_attr) = match check_state {
        FolderCheckState::Checked => ("adm-grab-tristate is-checked", "✓", "checked"),
        FolderCheckState::Partial => ("adm-grab-tristate is-partial", "−", "partial"),
        FolderCheckState::Unchecked => ("adm-grab-tristate", "", "unchecked"),
    };

    let node_for_toggle = node.clone();
    let path_for_collapse = path_key.clone();
    let folder_testid = if path_key.is_empty() {
        "tree-folder-root".to_string()
    } else {
        format!("tree-folder-{path_key}")
    };

    rsx! {
        div { class: "adm-grab-tree-branch",
            div {
                class: "adm-grab-tree-row is-folder",
                style: "padding-left: {indent_px + 6}px;",
                "data-testid": "{folder_testid}",
                button {
                    r#type: "button",
                    class: "adm-grab-tree-toggle",
                    onclick: move |_| {
                        let mut c = collapsed.write();
                        if c.contains(&path_for_collapse) {
                            c.remove(&path_for_collapse);
                        } else {
                            c.insert(path_for_collapse.clone());
                        }
                    },
                    if is_collapsed {
                        IconChevronRight { size: 13 }
                    } else {
                        IconChevronDown { size: 13 }
                    }
                }
                button {
                    r#type: "button",
                    class: "{chk_cls}",
                    "data-testid": "chk-{folder_testid}",
                    "data-check-state": "{chk_attr}",
                    onclick: move |_| {
                        let mut sel = selected_urls.write();
                        toggle_folder_selection(&node_for_toggle, &mut sel);
                    },
                    "{chk_glyph}"
                }
                span { class: "adm-nav-icon",
                    if is_collapsed {
                        IconFolder { size: 14 }
                    } else {
                        IconFolderOpen { size: 14 }
                    }
                }
                span { class: "adm-grab-tree-name", "{display_name}" }
                span { class: "adm-grab-tree-meta num", "{total_files}" }
            }

            if !is_collapsed {
                for (sub_name, sub_node) in node.subfolders.iter() {
                    FolderBranch {
                        key: "dir-{sub_node.path}",
                        node: sub_node.clone(),
                        depth: depth + 1,
                        display_name: sub_name.clone(),
                        selected_urls,
                        collapsed,
                    }
                }
                for file in node.files.iter() {
                    {
                        let furl = file.url.clone();
                        let furl_chk = furl.clone();
                        let checked = selected_urls.read().contains(&furl);
                        let file_indent = (depth + 1) * 18 + 24;
                        let size_str = file
                            .size_bytes
                            .map(format_bytes)
                            .unwrap_or_else(|| "—".to_string());

                        rsx! {
                            label {
                                key: "leaf-{furl}",
                                class: "adm-grab-tree-row",
                                style: "padding-left: {file_indent}px;",
                                "data-testid": "tree-file-{file.filename}",
                                input {
                                    r#type: "checkbox",
                                    checked: checked,
                                    onchange: move |evt| {
                                        let mut sel = selected_urls.write();
                                        if evt.checked() {
                                            sel.insert(furl_chk.clone());
                                        } else {
                                            sel.remove(&furl_chk);
                                        }
                                    },
                                }
                                span { class: "adm-grab-tree-name", title: "{file.url}", "{file.filename}" }
                                span { class: "adm-grab-tree-meta",
                                    span { class: "adm-cat-pill", "{file.resource_kind}" }
                                    span { class: "num", "{size_str}" }
                                    span { class: "num", "d{file.depth}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
