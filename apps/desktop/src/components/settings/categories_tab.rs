use adm_ipc::{AppSettings, CategoryRule, MessageBody};
use dioxus::prelude::*;
use std::path::Path;

use super::helpers::{format_list_comma, parse_extensions_list, parse_list_tokens};
use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconEdit, IconFolder, IconPlus, IconTrash};
use crate::state::DesktopState;
use crate::window_ops::pick_directory;

#[component]
pub fn CategoriesTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let categories = snap.categories.clone();
    drop(snap);

    let t = tr(lang).settings;
    let remember_dir = draft.read().remember_last_category_dir;

    let mut editing_id = use_signal(String::new);
    let mut form_name = use_signal(String::new);
    let mut form_exts = use_signal(String::new);
    let mut form_domains = use_signal(String::new);
    let mut form_save_dir = use_signal(String::new);
    let mut form_sort_order = use_signal(|| "10".to_string());

    let is_editing = !editing_id.read().is_empty();
    let ipc_save = ipc.clone();

    let card = "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]";
    let card_title = "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]";
    let field = "flex flex-col gap-[5px] min-w-0";
    let lbl = "text-[11.5px] font-semibold text-muted-foreground";
    let inp = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let inp_flex = "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 disabled:opacity-50 disabled:cursor-not-allowed";
    let btn_subtle = "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_icon = "inline-flex items-center justify-center w-8 h-8 p-0 rounded-(--radius) border border-border bg-card text-foreground transition-colors hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed";
    let btn_primary = "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:opacity-90 disabled:opacity-45 disabled:cursor-not-allowed";

    rsx! {
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-categories",
            section { class: card,
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: card_title,
                            IconFolder { size: 15 }
                            span { "{t.sec_categories}" }
                        }
                        p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_categories_desc}" }
                    }
                }

                // Global Remember Last Chosen Save Directory toggle (default off)
                div { class: field,
                    label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-remember-category-dir",
                            checked: remember_dir,
                            onchange: move |evt| {
                                draft.write().remember_last_category_dir = evt.checked();
                            },
                        }
                        span { "{t.lbl_remember_category_dir}" }
                    }
                    span { class: "text-[11px] text-muted-foreground", "{t.hint_remember_category_dir}" }
                }

                div { class: "px-[11px] py-[9px] rounded-(--radius) border border-status-info/35 bg-info-soft text-xs leading-[1.48]", "data-testid": "note-domain-priority",
                    "{t.cat_domain_priority_note}"
                }

                // Existing Category Rules List
                div { class: "flex flex-col gap-[7px]", "data-testid": "category-rules-list",
                    for cat in categories.into_iter() {
                        {
                            let is_builtin = cat.id.eq_ignore_ascii_case("general");
                            let cat_edit = cat.clone();
                            let cat_del_id = cat.id.clone();
                            let ipc_del = ipc.clone();
                            let exts_label = if cat.extensions.is_empty() {
                                "—".to_string()
                            } else {
                                format_list_comma(&cat.extensions)
                            };
                            let domains_label = if cat.domain_patterns.is_empty() {
                                "—".to_string()
                            } else {
                                format_list_comma(&cat.domain_patterns)
                            };
                            rsx! {
                                div {
                                    key: "cat-{cat.id}",
                                    class: "flex items-center justify-between gap-2.5 px-[11px] py-[9px] rounded-(--radius) border border-border bg-sidebar",
                                    "data-testid": "cat-row-{cat.id}",
                                    div { class: "flex-1 min-w-0 flex flex-col gap-[3px]",
                                        div { class: "flex items-center gap-[7px] flex-wrap text-[12.5px] font-semibold",
                                            span { "{cat.name}" }
                                            span { class: "text-[11px] text-muted-foreground px-1.5 py-px rounded-full bg-muted shrink-0 num", "#{cat.sort_order}" }
                                            if is_builtin {
                                                span { class: "inline-flex items-center gap-1 h-6 px-2 rounded-full bg-info-soft text-status-info text-[11px] font-semibold", "{t.cat_builtin_badge}" }
                                            }
                                        }
                                        div { class: "text-[11.5px] text-muted-foreground truncate num",
                                            "Dir: {cat.save_dir} · Ext: {exts_label}"
                                        }
                                        div { class: "text-[11.5px] text-muted-foreground truncate num",
                                            "Domains: {domains_label}"
                                        }
                                    }
                                    div { class: "inline-flex items-center gap-[5px] shrink-0",
                                        button {
                                            class: btn_icon,
                                            title: "{t.btn_edit}",
                                            onclick: move |_| {
                                                editing_id.set(cat_edit.id.clone());
                                                form_name.set(cat_edit.name.clone());
                                                form_exts.set(format_list_comma(&cat_edit.extensions));
                                                form_domains.set(format_list_comma(&cat_edit.domain_patterns));
                                                form_save_dir.set(cat_edit.save_dir.clone());
                                                form_sort_order.set(cat_edit.sort_order.to_string());
                                            },
                                            IconEdit { size: 13 }
                                        }
                                        if !is_builtin {
                                            button {
                                                class: btn_icon,
                                                title: "{t.btn_delete}",
                                                onclick: move |_| {
                                                    ipc_del.send(MessageBody::DeleteCategory {
                                                        id: cat_del_id.clone(),
                                                    });
                                                },
                                                IconTrash { size: 13 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Add / Edit Category Rule Form
            section { class: card, "data-testid": "category-editor-form",
                h3 { class: card_title,
                    IconPlus { size: 14 }
                    span { {if is_editing { t.cat_form_edit } else { t.cat_form_add }} }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: field,
                        label { class: lbl, "{t.lbl_cat_name}" }
                        input {
                            class: inp,
                            r#type: "text",
                            "data-testid": "inp-cat-name",
                            value: "{form_name}",
                            oninput: move |evt| form_name.set(evt.value()),
                        }
                    }
                    div { class: field,
                        label { class: lbl, "{t.lbl_cat_sort_order}" }
                        input {
                            class: "{inp} num",
                            r#type: "number",
                            value: "{form_sort_order}",
                            oninput: move |evt| form_sort_order.set(evt.value()),
                        }
                    }
                }
                div { class: field,
                    label { class: lbl, "{t.lbl_cat_domains}" }
                    input {
                        class: "{inp} num",
                        r#type: "text",
                        placeholder: "{t.ph_cat_domains}",
                        "data-testid": "inp-cat-domains",
                        value: "{form_domains}",
                        oninput: move |evt| form_domains.set(evt.value()),
                    }
                }
                div { class: field,
                    label { class: lbl, "{t.lbl_cat_extensions}" }
                    input {
                        class: "{inp} num",
                        r#type: "text",
                        placeholder: "mp4, mkv, webm",
                        "data-testid": "inp-cat-extensions",
                        value: "{form_exts}",
                        oninput: move |evt| form_exts.set(evt.value()),
                    }
                }
                div { class: field,
                    label { class: lbl, "{t.lbl_cat_save_dir}" }
                    div { class: "flex items-center gap-1.5 w-full",
                        input {
                            class: "{inp_flex} num",
                            r#type: "text",
                            "data-testid": "inp-cat-save-dir",
                            value: "{form_save_dir}",
                            oninput: move |evt| form_save_dir.set(evt.value()),
                        }
                        button {
                            class: btn_subtle,
                            onclick: move |_| {
                                let cur = form_save_dir.read().clone();
                                let init = (!cur.trim().is_empty()).then(|| Path::new(cur.trim()));
                                if let Some(picked) = pick_directory(init) {
                                    form_save_dir.set(picked.display().to_string());
                                }
                            },
                            "{t.btn_browse}"
                        }
                    }
                }
                div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                    div {}
                    div { class: "flex items-center gap-2",
                        if is_editing {
                            button {
                                class: btn_subtle,
                                onclick: move |_| {
                                    editing_id.set(String::new());
                                    form_name.set(String::new());
                                    form_exts.set(String::new());
                                    form_domains.set(String::new());
                                    form_save_dir.set(String::new());
                                    form_sort_order.set("10".into());
                                },
                                "{t.btn_cancel}"
                            }
                        }
                        button {
                            class: btn_primary,
                            disabled: form_name.read().trim().is_empty(),
                            "data-testid": "btn-upsert-category",
                            onclick: move |_| {
                                let category = CategoryRule {
                                    id: editing_id.read().trim().to_string(),
                                    name: form_name.read().trim().to_string(),
                                    extensions: parse_extensions_list(&form_exts.read()),
                                    domain_patterns: parse_list_tokens(&form_domains.read()),
                                    save_dir: form_save_dir.read().trim().to_string(),
                                    sort_order: form_sort_order.read().trim().parse().unwrap_or(10),
                                };
                                ipc_save.send(MessageBody::UpsertCategory { category });
                                editing_id.set(String::new());
                                form_name.set(String::new());
                                form_exts.set(String::new());
                                form_domains.set(String::new());
                                form_save_dir.set(String::new());
                                form_sort_order.set("10".into());
                            },
                            {if is_editing { t.btn_update } else { t.btn_add }}
                        }
                    }
                }
            }
        }
    }
}
