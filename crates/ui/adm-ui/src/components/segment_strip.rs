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
        div { class: "adm-wb-strip-wrap", "data-testid": "wb-segment-strip",
            div { class: "adm-wb-strip", "aria-label": "Dynamic work-stealing segments",
                for seg in slices.into_iter() {
                    {
                        let width_style = format!("width: {:.3}%;", seg.width_pct);
                        let fill_style = format!("width: {:.2}%;", seg.filled_ratio_pct);
                        let fill_cls = seg.tone.fill_class();
                        let lbl_cls = if seg.filled_ratio_pct >= 55.0 {
                            "adm-wb-seg-label on-fill"
                        } else {
                            "adm-wb-seg-label on-track"
                        };
                        let title = format!(
                            "{} · {} ({:.1}%–{:.1}%)",
                            seg.card_title, seg.speed_label, seg.start_pct, seg.end_pct
                        );
                        rsx! {
                            div {
                                key: "wb-seg-{seg.id}",
                                class: "adm-wb-seg",
                                style: "{width_style}",
                                title: "{title}",
                                div { class: "{fill_cls}", style: "{fill_style}" }
                                span { class: "{lbl_cls}", "{seg.short_label}" }
                            }
                        }
                    }
                }
                if task_active {
                    span { class: "adm-wb-shimmer", "aria-hidden": "true" }
                }
            }
            div { class: "adm-wb-bisect-note",
                span { strong { "{bisect_left}" } }
                span { "{bisect_right}" }
            }
        }

        div { class: "adm-wb-cards", "data-testid": "wb-worker-cards",
            for seg in card_slices.into_iter() {
                {
                    let card_cls = seg.tone.card_class();
                    let range_txt = format!("{:.1}%–{:.1}%", seg.start_pct, seg.end_pct);
                    rsx! {
                        div { key: "wb-card-{seg.id}", class: "{card_cls}",
                            strong { class: "adm-wb-card-id", "{seg.card_title}" }
                            span { class: "adm-wb-card-speed", "{seg.speed_label}" }
                            span { class: "adm-wb-card-range", "{range_txt}" }
                        }
                    }
                }
            }
        }
    }
}
