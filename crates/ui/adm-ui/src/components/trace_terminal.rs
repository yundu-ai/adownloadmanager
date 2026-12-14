//! Live Probe command bar and `$` Daemon Trace terminal card matching the official website UI.

use adm_ipc::{is_active_task_status, TaskStatusDto};
use dioxus::prelude::*;

use crate::segments::derive_terminal_lines;

#[component]
pub fn ProbeCommandBar(task: TaskStatusDto) -> Element {
    let active = is_active_task_status(&task.status);
    let summary = task
        .probe_summary
        .clone()
        .unwrap_or_else(|| format!("{} ({})", task.status, task.filename));

    rsx! {
        div { class: "adm-wb-probe-bar", "data-testid": "wb-probe-bar",
            span { class: "adm-wb-probe-prompt", "$" }
            span { "adm probe -> {summary}" }
            if active {
                span { class: "adm-wb-caret", "aria-hidden": "true" }
            }
        }
    }
}

#[component]
pub fn TraceTerminalCard(task: TaskStatusDto) -> Element {
    let lines = derive_terminal_lines(&task);

    rsx! {
        div {
            class: "adm-wb-terminal",
            "data-testid": "wb-trace-terminal",
            "aria-label": "adm-daemon live trace",
            for (idx, line) in lines.into_iter().enumerate() {
                span { key: "trace-{idx}", class: "adm-wb-log-line",
                    b { class: "adm-wb-log-prefix", "$" }
                    span { class: "adm-wb-log-text", "{line}" }
                }
            }
        }
    }
}
