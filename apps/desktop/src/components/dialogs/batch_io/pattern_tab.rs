use adm_ipc::batch_io::{expand_batch_pattern, DEFAULT_MAX_BATCH_ITEMS};
use adm_ipc::{BatchDownloadItem, MessageBody, MAIN_QUEUE_ID};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconDownload};
use crate::state::DesktopState;

/// Pure helper mapping expanded Batch Pattern URLs + optional referer/credentials into IPC items.
pub fn build_pattern_batch_items(
    urls: &[String],
    referer: &str,
    username: &str,
    password: &str,
) -> Vec<BatchDownloadItem> {
    let ref_opt = (!referer.trim().is_empty()).then(|| referer.trim().to_string());
    let user_opt = (!username.trim().is_empty()).then(|| username.trim().to_string());
    let pass_opt = user_opt
        .as_ref()
        .and_then(|_| (!password.is_empty()).then(|| password.to_string()));

    urls.iter()
        .map(|url| BatchDownloadItem {
            url: url.clone(),
            filename: None,
            referer: ref_opt.clone(),
            cookies: None,
            user_agent: None,
            username: user_opt.clone(),
            password: pass_opt.clone(),
            description: None,
            headers: HashMap::new(),
        })
        .collect()
}

#[component]
pub fn PatternTab(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let default_queue = state
        .read()
        .queues
        .first()
        .map(|q| q.queue_id.clone())
        .unwrap_or_else(|| MAIN_QUEUE_ID.to_string());

    let mut template = use_signal(String::new);
    let mut referer = use_signal(String::new);
    let mut username = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut category_name = use_signal(String::new);
    let mut queue_id = use_signal(move || default_queue);

    let snap = state.read();
    let lang = snap.ui.language;
    let categories = snap.categories.clone();
    let queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let d = s.dialogs;
    let b = s.batch_io;

    let raw_tpl = template.read().clone();
    let expansion = if raw_tpl.trim().is_empty() {
        Ok(Vec::new())
    } else {
        expand_batch_pattern(&raw_tpl, DEFAULT_MAX_BATCH_ITEMS)
    };

    let (expanded_urls, pattern_err) = match expansion {
        Ok(urls) => (urls, None),
        Err(err) => (Vec::new(), Some(err)),
    };
    let total_count = expanded_urls.len();
    let ipc_submit = ipc.clone();

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "batch-tab-pattern",
            div { class: "flex min-w-0 flex-col gap-1.5",
                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{b.pattern_url_label}" }
                input {
                    class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                    r#type: "text",
                    "data-testid": "input-batch-pattern",
                    placeholder: "{b.pattern_url_placeholder}",
                    value: "{template}",
                    oninput: move |evt| template.set(evt.value()),
                }
                span { class: "text-[11px] text-muted-foreground", "{b.pattern_syntax_hint}" }
            }

            if let Some(err) = pattern_err {
                div { class: "flex items-center gap-1.5 rounded border border-status-danger/45 bg-danger-soft px-2.5 py-2 text-xs text-status-danger", "data-testid": "batch-pattern-error",
                    IconAlertTriangle { size: 14 }
                    span { "{err}" }
                }
            }

            div { class: "flex flex-wrap items-center justify-between gap-2.5",
                span { class: "inline-flex h-6 items-center gap-1 rounded-full bg-info-soft px-2 text-[11px] font-semibold text-status-info num", "data-testid": "batch-pattern-count",
                    "{b.pattern_count_prefix}: {total_count}"
                }
                if total_count > 100 {
                    span { class: "text-[11px] text-muted-foreground", "{b.pattern_preview_cap_hint}" }
                }
            }

            // First-100 Live Preview Table
            div { class: "max-h-[190px] overflow-y-auto rounded-md border border-border bg-background", "data-testid": "batch-pattern-preview",
                if expanded_urls.is_empty() {
                    div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{b.pattern_empty_preview}" }
                } else {
                    for (idx, url) in expanded_urls.iter().take(100).enumerate() {
                        div { key: "pat-{idx}", class: "flex items-center gap-2 border-b border-border px-2.5 py-1.5 text-[11.5px] last:border-b-0",
                            span { class: "w-6 shrink-0 text-right text-muted-foreground num", "{idx + 1}" }
                            span { class: "min-w-0 flex-1 truncate num", title: "{url}", "{url}" }
                        }
                    }
                }
            }

            // Optional Referer & Server Credentials
            div { class: "flex min-w-0 flex-col gap-1.5",
                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{b.referer_label}" }
                input {
                    class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                    r#type: "url",
                    "data-testid": "input-batch-referer",
                    placeholder: "https://example.org/",
                    value: "{referer}",
                    oninput: move |evt| referer.set(evt.value()),
                }
            }

            div { class: "flex min-w-0 flex-col gap-1.5",
                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{b.credentials_heading}" }
                div { class: "grid grid-cols-2 gap-2.5",
                    input {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        r#type: "text",
                        "data-testid": "input-batch-username",
                        placeholder: "{b.username_label}",
                        value: "{username}",
                        oninput: move |evt| username.set(evt.value()),
                    }
                    input {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        r#type: "password",
                        "data-testid": "input-batch-password",
                        placeholder: "{b.password_label}",
                        value: "{password}",
                        oninput: move |evt| password.set(evt.value()),
                    }
                }
            }

            // Category & Queue Selectors
            div { class: "grid grid-cols-2 gap-2.5",
                div { class: "flex min-w-0 flex-col gap-1.5",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.category_label}" }
                    select {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        "data-testid": "select-batch-pattern-category",
                        value: "{category_name}",
                        onchange: move |evt| category_name.set(evt.value()),
                        option { value: "", "{d.category_auto}" }
                        for cat in categories.iter() {
                            option { key: "bp-cat-{cat.id}", value: "{cat.name}", "{cat.name}" }
                        }
                    }
                }
                div { class: "flex min-w-0 flex-col gap-1.5",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.queue_label}" }
                    select {
                        class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        "data-testid": "select-batch-pattern-queue",
                        value: "{queue_id}",
                        onchange: move |evt| queue_id.set(evt.value()),
                        for q in queues.iter() {
                            option { key: "bp-q-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                        }
                    }
                }
            }

            div { class: "flex items-center justify-end gap-2 pt-1",
                button {
                    r#type: "button",
                    class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                    disabled: total_count == 0,
                    "data-testid": "btn-submit-batch-pattern",
                    onclick: move |_| {
                        let Ok(urls) = expand_batch_pattern(&template.read(), DEFAULT_MAX_BATCH_ITEMS) else {
                            return;
                        };
                        if urls.is_empty() {
                            return;
                        }
                        let items = build_pattern_batch_items(
                            &urls,
                            &referer.read(),
                            &username.read(),
                            &password.read(),
                        );
                        let count = items.len();
                        let cat = {
                            let c = category_name.read().trim().to_string();
                            (!c.is_empty()).then_some(c)
                        };
                        let qid = {
                            let q = queue_id.read().trim().to_string();
                            (!q.is_empty()).then_some(q)
                        };
                        ipc_submit.send_and_refresh_tasks(MessageBody::BatchDownloadFiles {
                            items,
                            queue_id: qid,
                            category: cat,
                        });
                        let mut st = state.write();
                        st.ui.transient_notice = Some(format!("{}: {count}", b.batch_submitted_notice));
                        st.close_dialog();
                    },
                    IconDownload { size: 14 }
                    span { "{b.enqueue_batch_btn} ({total_count})" }
                }
            }
        }
    }
}
