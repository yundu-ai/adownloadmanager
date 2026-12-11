use adm_ipc::GrabberResourceDto;
use dioxus::prelude::*;
use std::collections::HashSet;

use crate::components::grabber::helpers::{is_image_resource, FlatSortColumn};
use crate::format::format_bytes;
use crate::i18n::{tr, Language};
use crate::icons::{IconImage, IconSortIndicator};

#[component]
pub fn GrabberFlatView(
    resources: Vec<GrabberResourceDto>,
    mut selected_urls: Signal<HashSet<String>>,
    mut sort_col: Signal<FlatSortColumn>,
    mut sort_asc: Signal<bool>,
    lang: Language,
) -> Element {
    let g = tr(lang).grabber;
    let cur_col = *sort_col.read();
    let cur_asc = *sort_asc.read();

    let mut toggle_sort = move |col: FlatSortColumn| {
        if *sort_col.read() == col {
            let next = !*sort_asc.read();
            sort_asc.set(next);
        } else {
            sort_col.set(col);
            sort_asc.set(true);
        }
    };

    rsx! {
        table { class: "adm-grab-flat-table", "data-testid": "grabber-view-flat",
            thead {
                tr {
                    th { style: "width: 34px;" }
                    for (col, label) in [
                        (FlatSortColumn::Filename, g.col_filename),
                        (FlatSortColumn::Kind, g.col_kind),
                    ] {
                        th {
                            button {
                                r#type: "button",
                                class: "adm-th-btn",
                                onclick: move |_| toggle_sort(col),
                                span { "{label}" }
                                if cur_col == col {
                                    IconSortIndicator { asc: cur_asc }
                                }
                            }
                        }
                    }
                    th { "{g.col_mime}" }
                    for (col, label) in [
                        (FlatSortColumn::Size, g.col_size),
                        (FlatSortColumn::Depth, g.col_depth),
                        (FlatSortColumn::Path, g.col_path),
                    ] {
                        th {
                            button {
                                r#type: "button",
                                class: "adm-th-btn",
                                onclick: move |_| toggle_sort(col),
                                span { "{label}" }
                                if cur_col == col {
                                    IconSortIndicator { asc: cur_asc }
                                }
                            }
                        }
                    }
                }
            }
            tbody {
                for res in resources.iter() {
                    {
                        let furl = res.url.clone();
                        let furl_row = furl.clone();
                        let checked = selected_urls.read().contains(&furl);
                        let mime_str = res.mime.as_deref().unwrap_or("—");
                        let size_str = res.size_bytes.map(format_bytes).unwrap_or_else(|| "—".into());

                        rsx! {
                            tr {
                                key: "flat-{furl}",
                                class: if checked { "is-selected" } else { "" },
                                "data-testid": "flat-row-{res.filename}",
                                td {
                                    input {
                                        r#type: "checkbox",
                                        checked: checked,
                                        onchange: move |evt| {
                                            let mut sel = selected_urls.write();
                                            if evt.checked() {
                                                sel.insert(furl_row.clone());
                                            } else {
                                                sel.remove(&furl_row);
                                            }
                                        },
                                    }
                                }
                                td { title: "{res.url}", "{res.filename}" }
                                td { span { class: "adm-cat-pill", "{res.resource_kind}" } }
                                td { class: "num", "{mime_str}" }
                                td { class: "num", "{size_str}" }
                                td { class: "num", "{res.depth}" }
                                td { class: "num", title: "{res.relative_path}", "{res.relative_path}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn GrabberThumbnailGrid(
    resources: Vec<GrabberResourceDto>,
    mut selected_urls: Signal<HashSet<String>>,
) -> Element {
    let mut failed_urls = use_signal(HashSet::<String>::new);

    rsx! {
        div { class: "adm-grab-thumb-grid", "data-testid": "grabber-view-thumbnails",
            for (idx, res) in resources.iter().enumerate() {
                {
                    let furl = res.url.clone();
                    let furl_card = furl.clone();
                    let furl_chk = furl.clone();
                    let furl_err = furl.clone();
                    let checked = selected_urls.read().contains(&furl);
                    let show_img = is_image_resource(res) && !failed_urls.read().contains(&furl);
                    let size_str = res.size_bytes.map(format_bytes).unwrap_or_else(|| "—".into());

                    rsx! {
                        div {
                            key: "thumb-{furl}",
                            class: if checked { "adm-grab-thumb-card is-selected" } else { "adm-grab-thumb-card" },
                            "data-testid": "thumb-card-{idx}",
                            onclick: move |_| {
                                let mut sel = selected_urls.write();
                                if !sel.remove(&furl_card) {
                                    sel.insert(furl_card.clone());
                                }
                            },
                            div { class: "adm-grab-thumb-media",
                                span {
                                    class: "adm-grab-thumb-check",
                                    onclick: move |evt| evt.stop_propagation(),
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
                                }
                                if show_img {
                                    img {
                                        class: "adm-grab-thumb-img",
                                        src: "{res.url}",
                                        alt: "{res.filename}",
                                        loading: "lazy",
                                        onerror: move |_| {
                                            failed_urls.write().insert(furl_err.clone());
                                        },
                                    }
                                } else {
                                    div {
                                        class: "adm-grab-thumb-fallback",
                                        "data-testid": "thumb-fallback-{idx}",
                                        IconImage { size: 22 }
                                        span { "{res.resource_kind}" }
                                    }
                                }
                            }
                            div { class: "adm-grab-thumb-meta",
                                span { class: "adm-grab-thumb-name", title: "{res.filename}", "{res.filename}" }
                                div { class: "adm-grab-thumb-sub num",
                                    span { "{res.resource_kind}" }
                                    span { "{size_str}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
