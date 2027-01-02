//! Per-worker connection details list for the selected task.

use adm_desktop_core::format::{format_bytes, format_speed};
use adm_desktop_core::i18n::Strings;
use adm_ipc::TaskStatusDto;
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;

use crate::ui::kit::{body_text, card, divider, hstack, muted_text, title_text, vstack};

pub fn connection_table_node(task: &TaskStatusDto, s: &'static Strings) -> WidgetNode {
    let ins = s.inspector;
    let mut rows = vec![
        hstack(
            vec![
                title_text(
                    format!("{} ({})", ins.connections_title, task.active_workers),
                    12.5,
                ),
                muted_text(format!("splits: {}", task.total_splits)),
            ],
            6.0,
            FlexAlign::SpaceBetween,
        ),
        divider(),
    ];

    if task.segments.is_empty() {
        rows.push(muted_text(ins.no_connections));
    } else {
        for seg in task.segments.iter().take(24) {
            let worker_label = match (seg.worker_id, seg.stolen_from) {
                (Some(w), Some(from)) => format!("W{}* (←#{from})", w + 1),
                (Some(w), None) => format!("W{}", w + 1),
                (None, _) => format!("#{}", seg.id),
            };
            let state_label = if seg.detail_state.is_empty() {
                seg.state.as_str()
            } else {
                seg.detail_state.as_str()
            };
            let range = format!("{}..{}", format_bytes(seg.start), format_bytes(seg.end));
            rows.push(vstack(
                vec![
                    hstack(
                        vec![
                            body_text(format!("{worker_label} · {state_label}")),
                            muted_text(format_speed(seg.speed_bps)),
                        ],
                        6.0,
                        FlexAlign::SpaceBetween,
                    ),
                    muted_text(format!(
                        "{range} · {} {}",
                        format_bytes(seg.downloaded_bytes),
                        ins.conn_downloaded
                    )),
                ],
                2.0,
            ));
        }
    }

    card(rows, 5.0)
}
