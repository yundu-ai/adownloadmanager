use adm_ipc::SegmentDto;
use dioxus::prelude::*;

use crate::format::{format_bytes, format_speed};
use crate::i18n::{tr, Language};

pub fn render_connection_table(segments: &[SegmentDto], lang: Language) -> Element {
    let s = tr(lang).inspector;
    let th_cls = "sticky top-0 px-1.5 py-1 text-left border-b border-border whitespace-nowrap bg-sidebar text-muted-foreground font-semibold";
    let td_cls = "px-1.5 py-1 text-left border-b border-border whitespace-nowrap";
    let td_num_cls = "px-1.5 py-1 text-left border-b border-border whitespace-nowrap num";

    rsx! {
        section { class: "px-[11px] py-2.5 rounded-(--radius) border border-border bg-card flex flex-col gap-2", "data-testid": "inspector-connection-table",
            div { class: "flex items-center justify-between gap-2",
                span { class: "inline-flex items-center gap-[5px] text-xs font-semibold text-foreground", "{s.connections_title}" }
                span { class: "text-[11px] text-muted-foreground num", "{segments.len()}" }
            }
            if segments.is_empty() {
                div { class: "p-2 text-center text-[11.5px] text-muted-foreground", "{s.no_connections}" }
            } else {
                div { class: "max-h-[164px] overflow-auto rounded-sm border border-border",
                    table { class: "w-full border-collapse text-[11px]",
                        thead {
                            tr {
                                th { class: th_cls, "{s.conn_id}" }
                                th { class: th_cls, "{s.conn_state}" }
                                th { class: th_cls, "{s.conn_downloaded}" }
                                th { class: th_cls, "{s.conn_speed}" }
                                th { class: th_cls, "{s.conn_range}" }
                            }
                        }
                        tbody {
                            for seg in segments.iter() {
                                {
                                    let state_txt = if !seg.detail_state.is_empty() {
                                        seg.detail_state.as_str()
                                    } else {
                                        seg.state.as_str()
                                    };
                                    let range_txt = format!(
                                        "{}–{}",
                                        format_bytes(seg.start),
                                        format_bytes(seg.end)
                                    );
                                    rsx! {
                                        tr { key: "conn-{seg.id}",
                                            td { class: td_num_cls, "{seg.id}" }
                                            td { class: td_cls, title: "{state_txt}", "{state_txt}" }
                                            td { class: td_num_cls, "{format_bytes(seg.downloaded_bytes)}" }
                                            td { class: td_num_cls, "{format_speed(seg.speed_bps)}" }
                                            td { class: td_num_cls, title: "{seg.start}-{seg.end}", "{range_txt}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
