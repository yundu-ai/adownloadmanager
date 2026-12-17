//! 36px Dynamic Work-Stealing Segment Strip & Worker Metric Cards matching the official website UI.

use adm_ipc::{is_active_task_status, TaskStatusDto};
use dioxus::prelude::*;

use crate::segments::{derive_bisect_summary, derive_workbench_segments};

#[component]
pub fn SegmentStripPanel(task: TaskStatusDto, zh_cn: bool) -> Element {
    let slices = derive_workbench_segments(&task);
    let (bisect_left, bisect_right) = derive_bisect_summary(&task, &slices, zh_cn);
    let task_active = is_active_task_status(&task.status);
    let card_slices: Vec<_> = slices.iter().take(4).cloned().collect();

    rsx! {
        div { class: "flex flex-col gap-2", "data-testid": "wb-segment-strip",
            div {
                class: "relative flex h-9 w-full overflow-hidden rounded-lg border border-terminal-border bg-background",
                "aria-label": "Dynamic work-stealing segments",
                for seg in slices.into_iter() {
                    {
                        let width_style = format!("width: {:.3}%;", seg.width_pct);
                        let fill_style = format!("width: {:.2}%;", seg.filled_ratio_pct);
                        let fill_cls = seg.tone.fill_class();
                        let lbl_cls = if seg.filled_ratio_pct >= 55.0 {
                            "relative z-2 font-mono text-[11px] font-[650] whitespace-nowrap px-[3px] text-primary-foreground"
                        } else {
                            "relative z-2 font-mono text-[11px] font-[650] whitespace-nowrap px-[3px] text-foreground"
                        };
                        let title = format!(
                            "{} · {} ({:.1}%–{:.1}%)",
                            seg.card_title, seg.speed_label, seg.start_pct, seg.end_pct
                        );
                        rsx! {
                            div {
                                key: "wb-seg-{seg.id}",
                                class: "relative h-full flex items-center justify-center border-r border-terminal last:border-r-0 overflow-hidden transition-[width] duration-260 ease-out",
                                style: "{width_style}",
                                title: "{title}",
                                div { class: "{fill_cls}", style: "{fill_style}" }
                                span { class: "{lbl_cls}", "{seg.short_label}" }
                            }
                        }
                    }
                }
                if task_active {
                    span {
                        class: "absolute inset-y-0 left-0 w-[34%] pointer-events-none bg-[linear-gradient(90deg,transparent,rgba(255,255,255,0.38),transparent)] animate-[adm-wb-shimmer_2.4s_ease-in-out_infinite] motion-reduce:animate-none in-data-[reduced-motion=true]:animate-none",
                        "aria-hidden": "true",
                    }
                }
            }
            div { class: "flex flex-wrap items-center justify-between gap-2 font-mono text-[11.5px] text-terminal-muted",
                span { strong { class: "text-foreground font-semibold", "{bisect_left}" } }
                span { "{bisect_right}" }
            }
        }

        div {
            class: "grid grid-cols-[repeat(auto-fit,minmax(min(100%,138px),1fr))] gap-[10px]",
            "data-testid": "wb-worker-cards",
            for seg in card_slices.into_iter() {
                {
                    let card_cls = seg.tone.card_class();
                    let range_txt = format!("{:.1}%–{:.1}%", seg.start_pct, seg.end_pct);
                    rsx! {
                        div { key: "wb-card-{seg.id}", class: "{card_cls}",
                            strong { class: "font-[650] text-foreground", "{seg.card_title}" }
                            span { class: "text-primary tabular-nums", "{seg.speed_label}" }
                            span { class: "text-[11px] text-terminal-muted tabular-nums", "{range_txt}" }
                        }
                    }
                }
            }
        }
    }
}
