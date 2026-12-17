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

    let th_cls = "sticky top-0 z-2 px-2.5 py-[7px] border-b border-border bg-sidebar text-muted-foreground text-left text-[11.5px] font-semibold whitespace-nowrap overflow-hidden text-ellipsis max-w-[280px]";
    let th_btn_cls = "inline-flex items-center gap-1 border-0 bg-transparent p-0 text-inherit font-inherit hover:text-foreground";
    let td_cls = "px-2.5 py-[7px] border-b border-border text-left text-xs whitespace-nowrap overflow-hidden text-ellipsis max-w-[280px]";
    let td_num_cls = "px-2.5 py-[7px] border-b border-border text-left text-xs whitespace-nowrap overflow-hidden text-ellipsis max-w-[280px] num";

    rsx! {
        table { class: "w-full border-collapse", "data-testid": "grabber-view-flat",
            thead {
                tr {
                    th { class: th_cls, style: "width: 34px;" }
                    for (col, label) in [
                        (FlatSortColumn::Filename, g.col_filename),
                        (FlatSortColumn::Kind, g.col_kind),
                    ] {
                        th { class: th_cls,
                            button {
                                r#type: "button",
                                class: th_btn_cls,
                                onclick: move |_| toggle_sort(col),
                                span { "{label}" }
                                if cur_col == col {
                                    IconSortIndicator { asc: cur_asc }
                                }
                            }
                        }
                    }
                    th { class: th_cls, "{g.col_mime}" }
                    for (col, label) in [
                        (FlatSortColumn::Size, g.col_size),
                        (FlatSortColumn::Depth, g.col_depth),
                        (FlatSortColumn::Path, g.col_path),
                    ] {
                        th { class: th_cls,
                            button {
                                r#type: "button",
                                class: th_btn_cls,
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
                                class: if checked { "bg-accent-soft hover:bg-accent" } else { "hover:bg-accent" },
                                "data-testid": "flat-row-{res.filename}",
                                td { class: td_cls,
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
                                td { class: td_cls, title: "{res.url}", "{res.filename}" }
                                td { class: td_cls,
                                    span { class: "inline-flex items-center max-w-full px-[7px] py-px rounded-sm bg-muted text-foreground text-[11px] font-medium overflow-hidden text-ellipsis", "{res.resource_kind}" }
                                }
                                td { class: td_num_cls, "{mime_str}" }
                                td { class: td_num_cls, "{size_str}" }
                                td { class: td_num_cls, "{res.depth}" }
                                td { class: td_num_cls, title: "{res.relative_path}", "{res.relative_path}" }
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

    let card_selected = "relative rounded-(--radius) overflow-hidden cursor-pointer border border-primary ring-[1.5px] ring-primary bg-sidebar flex flex-col transition-colors";
    let card_idle = "relative rounded-(--radius) overflow-hidden cursor-pointer border border-border bg-sidebar flex flex-col transition-colors";

    rsx! {
        div { class: "p-3.5 grid grid-cols-[repeat(auto-fill,minmax(168px,1fr))] gap-3", "data-testid": "grabber-view-thumbnails",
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
                            class: if checked { card_selected } else { card_idle },
                            "data-testid": "thumb-card-{idx}",
                            onclick: move |_| {
                                let mut sel = selected_urls.write();
                                if !sel.remove(&furl_card) {
                                    sel.insert(furl_card.clone());
                                }
                            },
                            div { class: "relative h-[118px] bg-muted flex items-center justify-center overflow-hidden",
                                span {
                                    class: "absolute top-1.5 left-1.5 z-2 p-[3px] rounded-sm bg-black/60 inline-flex",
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
                                        class: "w-full h-full object-cover block",
                                        src: "{res.url}",
                                        alt: "{res.filename}",
                                        loading: "lazy",
                                        onerror: move |_| {
                                            failed_urls.write().insert(furl_err.clone());
                                        },
                                    }
                                } else {
                                    div {
                                        class: "flex flex-col items-center gap-[5px] text-muted-foreground text-[11px] font-semibold",
                                        "data-testid": "thumb-fallback-{idx}",
                                        IconImage { size: 22 }
                                        span { "{res.resource_kind}" }
                                    }
                                }
                            }
                            div { class: "px-2 py-[7px] flex flex-col gap-[3px]",
                                span { class: "truncate text-[11.5px] font-semibold", title: "{res.filename}", "{res.filename}" }
                                div { class: "flex items-center justify-between text-[10.5px] text-muted-foreground num",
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
