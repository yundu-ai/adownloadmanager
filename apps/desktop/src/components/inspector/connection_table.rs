use adm_ipc::SegmentDto;
use dioxus::prelude::*;

use crate::format::{format_bytes, format_speed};
use crate::i18n::{tr, Language};

pub fn render_connection_table(segments: &[SegmentDto], lang: Language) -> Element {
    let s = tr(lang).inspector;

    rsx! {
        section { class: "adm-insp-section", "data-testid": "inspector-connection-table",
            div { class: "adm-insp-section-head",
                span { class: "adm-insp-section-title", "{s.connections_title}" }
                span { class: "adm-insp-stat num", "{segments.len()}" }
            }
            if segments.is_empty() {
                div { class: "adm-insp-empty", "{s.no_connections}" }
            } else {
                div { class: "adm-conn-table-wrap",
                    table { class: "adm-conn-table",
                        thead {
                            tr {
                                th { "{s.conn_id}" }
                                th { "{s.conn_state}" }
                                th { "{s.conn_downloaded}" }
                                th { "{s.conn_speed}" }
                                th { "{s.conn_range}" }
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
                                            td { class: "num", "{seg.id}" }
                                            td { title: "{state_txt}", "{state_txt}" }
                                            td { class: "num", "{format_bytes(seg.downloaded_bytes)}" }
                                            td { class: "num", "{format_speed(seg.speed_bps)}" }
                                            td { class: "num", title: "{seg.start}-{seg.end}", "{range_txt}" }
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
