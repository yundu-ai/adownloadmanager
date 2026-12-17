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
        div {
            class: "flex items-center gap-[7px] px-3 py-2 rounded-md border border-terminal-border bg-foreground/5 font-mono text-[12px] text-terminal-foreground overflow-hidden",
            "data-testid": "wb-probe-bar",
            span { class: "text-primary font-semibold select-none", "$" }
            span { "adm probe -> {summary}" }
            if active {
                span {
                    class: "inline-block w-[6px] h-[14px] bg-primary animate-[adm-wb-caret_1.1s_steps(1)_infinite] motion-reduce:animate-none in-data-[reduced-motion=true]:animate-none",
                    "aria-hidden": "true",
                }
            }
        }
    }
}

#[component]
pub fn TraceTerminalCard(task: TaskStatusDto) -> Element {
    let lines = derive_terminal_lines(&task);

    rsx! {
        div {
            class: "flex flex-col gap-[6px] px-[14px] py-[13px] rounded-lg border border-terminal-border bg-[color-mix(in_oklch,var(--background)_82%,var(--terminal))] font-mono text-[12px] leading-[1.55] text-terminal-foreground min-h-[112px]",
            "data-testid": "wb-trace-terminal",
            "aria-label": "adm-daemon live trace",
            for (idx, line) in lines.into_iter().enumerate() {
                span { key: "trace-{idx}", class: "flex gap-2 items-baseline",
                    b { class: "text-primary font-[650] select-none shrink-0", "$" }
                    span { class: "wrap-break-word", "{line}" }
                }
            }
        }
    }
}
