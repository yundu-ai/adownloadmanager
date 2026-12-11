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
        "verified" | "match" => ("adm-status-badge is-completed", s.checksum_verified),
        "mismatch" => ("adm-status-badge is-failed", s.checksum_mismatch),
        _ => ("adm-status-badge is-queued", s.checksum_computed),
    });

    let tid_verify = task_id.clone();
    let ipc_verify = ipc.clone();

    rsx! {
        section { class: "adm-insp-section", "data-testid": "inspector-checksum-panel",
            div { class: "adm-insp-section-head",
                span { class: "adm-insp-section-title",
                    IconShield { size: 13 }
                    span { "{s.checksum_title}" }
                }
                if let Some((cls, txt)) = status_badge {
                    span { class: "{cls}", "data-testid": "checksum-status-badge", "{txt}" }
                }
            }

            div { class: "adm-insp-row",
                select {
                    class: "adm-select adm-select-sm",
                    "data-testid": "checksum-algo-select",
                    value: "{algorithm}",
                    onchange: move |evt| algorithm.set(evt.value()),
                    option { value: "sha256", "SHA-256" }
                    option { value: "sha1", "SHA-1" }
                    option { value: "md5", "MD5" }
                }
                input {
                    class: "adm-input adm-input-sm num",
                    r#type: "text",
                    placeholder: "{s.checksum_expected_placeholder}",
                    value: "{expected_input}",
                    oninput: move |evt| expected_input.set(evt.value()),
                }
            }

            button {
                class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                div { class: "adm-inline-error", "{err}" }
            }

            if let Some(actual) = actual_checksum.as_deref().filter(|v| !v.is_empty()) {
                div { class: "adm-insp-kv",
                    span { class: "adm-insp-k", "{s.checksum_actual}" }
                    code { class: "adm-insp-code num", "{actual}" }
                }
            }

            if let Some(pp) = post_process_result.as_deref().filter(|v| !v.is_empty()) {
                div { class: "adm-insp-kv",
                    span { class: "adm-insp-k", "{s.post_process_label}" }
                    span { class: "adm-insp-v", "{pp}" }
                }
            }
        }
    }
}
