//! Sidebar Download Quota gauge showing usage progress, reset countdown, and QuotaPaused count.

use adm_desktop_core::format::{format_bytes, format_duration};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_widget::{ProgressBar, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{card, divider, hstack, muted_text, status_badge, title_text};

pub fn quota_gauge_node(ctx: &AppCtx) -> WidgetNode {
    let st = ctx.state.get();
    let Some(ref quota) = st.quota else {
        return WidgetNode::empty();
    };
    let s = &ctx.strings().sidebar;
    let tokens = current_theme_tokens();

    let mut children = vec![divider(), title_text(s.quota_title, 11.5)];

    if !quota.enabled {
        children.push(muted_text(s.quota_disabled));
        return card(children, 4.0);
    }

    let ratio = quota.usage_ratio() as f32;
    let bar_color = if quota.has_paused_tasks() {
        tokens.status_warning
    } else {
        tokens.accent_primary
    };
    children.push(WidgetNode::component(
        ProgressBar::determinate(ratio)
            .width(172.0)
            .height(6.0)
            .fill_color(bar_color),
    ));
    children.push(hstack(
        vec![
            muted_text(format!(
                "{} / {}",
                format_bytes(quota.used_bytes),
                format_bytes(quota.limit_bytes)
            )),
            muted_text(format!(
                "{} {}",
                s.quota_reset_prefix,
                format_duration(quota.reset_in_secs)
            )),
        ],
        4.0,
        FlexAlign::SpaceBetween,
    ));

    if quota.has_paused_tasks() {
        children.push(status_badge(
            format!(
                "{} ({})",
                s.quota_paused_pill,
                quota.quota_paused_task_ids.len()
            ),
            tokens.status_warning,
        ));
    }

    card(children, 5.0)
}
