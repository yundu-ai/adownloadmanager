use adm_ipc::MessageBody;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::{tr, Language};
use crate::icons::IconShield;
use crate::state::DesktopState;

#[component]
pub fn ChecksumPanel(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    task_id: String,
    expected_checksum: Option<String>,
    actual_checksum: Option<String>,
    checksum_status: Option<String>,
    post_process_result: Option<String>,
    lang: Language,
) -> Element {
    let mut tracked_task = use_signal(|| task_id.clone());
    let mut algorithm = use_signal(|| "sha256".to_string());
    let mut expected_input = use_signal(|| expected_checksum.clone().unwrap_or_default());
    let mut verifying = use_signal(|| false);
    let mut error_msg = use_signal(|| Option::<String>::None);

    if *tracked_task.read() != task_id {
        tracked_task.set(task_id.clone());
        expected_input.set(expected_checksum.clone().unwrap_or_default());
        error_msg.set(None);
        verifying.set(false);
    }

    let s = tr(lang).inspector;
    let status_badge = checksum_status.as_deref().map(|st| match st {
        "verified" | "match" => (
            "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-accent-soft text-status-success",
            s.checksum_verified,
        ),
        "mismatch" => (
            "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-danger-soft text-status-danger",
            s.checksum_mismatch,
        ),
        _ => (
            "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-info-soft text-status-info",
            s.checksum_computed,
        ),
    });

    let tid_verify = task_id.clone();
    let ipc_verify = ipc.clone();

    rsx! {
        section { class: "px-[11px] py-2.5 rounded-(--radius) border border-border bg-card flex flex-col gap-2", "data-testid": "inspector-checksum-panel",
            div { class: "flex items-center justify-between gap-2",
                span { class: "inline-flex items-center gap-[5px] text-xs font-semibold text-foreground",
                    IconShield { size: 13 }
                    span { "{s.checksum_title}" }
                }
                if let Some((cls, txt)) = status_badge {
                    span { class: "{cls}", "data-testid": "checksum-status-badge", "{txt}" }
                }
            }

            div { class: "flex items-center gap-1.5",
                select {
                    class: "w-full min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft",
                    "data-testid": "checksum-algo-select",
                    value: "{algorithm}",
                    onchange: move |evt| algorithm.set(evt.value()),
                    option { value: "sha256", "SHA-256" }
                    option { value: "sha1", "SHA-1" }
                    option { value: "md5", "MD5" }
                }
                input {
                    class: "w-full min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft num",
                    r#type: "text",
                    placeholder: "{s.checksum_expected_placeholder}",
                    value: "{expected_input}",
                    oninput: move |evt| expected_input.set(evt.value()),
                }
            }

            button {
                class: "inline-flex items-center justify-center gap-1.5 h-7 px-[9px] rounded-(--radius) border border-border bg-card text-foreground text-xs font-medium whitespace-nowrap hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
                "data-testid": "btn-verify-checksum",
                disabled: *verifying.read(),
                onclick: move |_| {
                    let algo = algorithm.read().clone();
                    let raw_exp = expected_input.read().trim().to_string();
                    let formatted_expected = if raw_exp.is_empty() {
                        None
                    } else if raw_exp.contains(':') {
                        Some(raw_exp)
                    } else {
                        Some(format!("{algo}:{raw_exp}"))
                    };
                    let tid = tid_verify.clone();
                    let ipc_req = ipc_verify.clone();
                    verifying.set(true);
                    error_msg.set(None);
                    spawn(async move {
                        let resp = ipc_req
                            .request(MessageBody::VerifyTaskChecksum {
                                task_id: tid.clone(),
                                expected_checksum: formatted_expected,
                                algorithm: Some(algo),
                            })
                            .await;
                        verifying.set(false);
                        match resp {
                            Ok(msg @ MessageBody::ChecksumResult { .. }) => {
                                state.write().apply_message(msg);
                            }
                            Ok(MessageBody::Error { message, .. }) => {
                                error_msg.set(Some(message));
                            }
                            Err(e) => error_msg.set(Some(e)),
                            _ => {}
                        }
                    });
                },
                if *verifying.read() { "{s.checksum_verifying}" } else { "{s.checksum_verify}" }
            }

            if let Some(err) = error_msg.read().as_ref() {
                div { class: "px-2 py-1.5 rounded-sm bg-danger-soft text-status-danger text-[11.5px]", "{err}" }
            }

            if let Some(actual) = actual_checksum.as_deref().filter(|v| !v.is_empty()) {
                div { class: "flex flex-col gap-0.5 text-[11.5px]",
                    span { class: "text-[11px] text-muted-foreground", "{s.checksum_actual}" }
                    code { class: "block px-[7px] py-[5px] rounded-sm bg-muted text-[11px] break-all num", "{actual}" }
                }
            }

            if let Some(pp) = post_process_result.as_deref().filter(|v| !v.is_empty()) {
                div { class: "flex flex-col gap-0.5 text-[11.5px]",
                    span { class: "text-[11px] text-muted-foreground", "{s.post_process_label}" }
                    span { class: "text-foreground", "{pp}" }
                }
            }
        }
    }
}
