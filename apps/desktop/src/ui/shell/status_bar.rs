//! Bottom status bar showing connection state, visible/total task counts, selection, proxy, and
//! live aggregate download speed.

use adm_desktop_core::format::format_speed;
use adm_desktop_core::state::ConnectionStatus;
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::theme::AdmWorkbenchColors;
use crate::ui::kit::{hstack, muted_text, status_badge};

pub fn status_bar_node(ctx: &AppCtx) -> WidgetNode {
    let st = ctx.state.get();
    let s = ctx.strings();
    let tokens = current_theme_tokens();
    let is_dark = tokens.surface_canvas.r < 128;
    let wb = AdmWorkbenchColors::for_dark(is_dark, st.ui.preset);

    let total_count = st.tasks.len();
    let visible_count = st.visible_tasks().len();
    let selected_count = st.selected_ids.len();
    let total_speed = st.total_speed_bps();
    let (conn_label, conn_color) = match &st.connection.status {
        ConnectionStatus::Connected => (s.common.connected, tokens.status_success),
        ConnectionStatus::Connecting => (s.common.connecting, tokens.status_warning),
        ConnectionStatus::Reconnecting => (s.common.reconnecting, tokens.status_warning),
        ConnectionStatus::Error(_) => (s.common.disconnected, tokens.status_danger),
    };

    let mut left_summary = format!("{visible_count} / {total_count} {}", s.common.tasks_unit);
    if selected_count > 0 {
        left_summary.push_str(&format!(" · {} {selected_count}", s.table.selected_prefix));
    }

    let mut right_summary = String::new();
    if !st.resolved_proxy.is_empty() {
        right_summary.push_str(&format!(
            "{}: {} · ",
            s.views.proxy_info_label, st.resolved_proxy
        ));
    }
    right_summary.push_str(&format_speed(total_speed));

    hstack(
        vec![
            hstack(
                vec![
                    status_badge(conn_label, conn_color),
                    muted_text(left_summary),
                ],
                8.0,
                FlexAlign::Start,
            ),
            muted_text(right_summary),
        ],
        8.0,
        FlexAlign::SpaceBetween,
    )
    .with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::SpaceBetween,
            cross_align: FlexAlign::Center,
            gap: 8.0,
        })),
        padding: Some(Insets::new(5.0, 14.0, 5.0, 14.0)),
        background_color: Some(wb.sidebar_bg),
        border: Some(Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        }),
        ..Style::default()
    })
}
