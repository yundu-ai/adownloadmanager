//! Collapsible left navigation sidebar with domain views, task filters, categories, queues,
//! pending Download Offers, quota gauge, and Grabber project shortcuts.

use adm_desktop_core::state::{ActiveView, SidebarFilter};
use adm_desktop_core::window_types::WindowKey;
use adm_ipc::QueueType;
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::theme::AdmWorkbenchColors;
use crate::ui::grabber::sidebar_nav_node;
use crate::ui::kit::{divider, muted_text, nav_item, status_badge, vstack};
use crate::ui::tasks::quota_gauge_node;

pub fn sidebar_node(ctx: &AppCtx) -> WidgetNode {
    let st = ctx.state.get();
    if st.ui.sidebar_collapsed {
        return WidgetNode::empty();
    }
    let s = ctx.strings();
    let tokens = current_theme_tokens();
    let is_dark = tokens.surface_canvas.r < 128;
    let wb = AdmWorkbenchColors::for_dark(is_dark, st.ui.preset);
    let counts = st.sidebar_counts();
    let active_view = st.ui.active_view;
    let active_filter = st.filter.clone();

    let mut sections: Vec<WidgetNode> = Vec::new();

    // Task status filters
    sections.push(muted_text(s.sidebar.section_status));
    let status_filters = [
        (
            SidebarFilter::All,
            format!("{} ({})", s.sidebar.filter_all, counts.all),
        ),
        (
            SidebarFilter::Active,
            format!("{} ({})", s.sidebar.filter_active, counts.active),
        ),
        (
            SidebarFilter::Queued,
            format!("{} ({})", s.sidebar.filter_queued, counts.queued),
        ),
        (
            SidebarFilter::Completed,
            format!("{} ({})", s.sidebar.filter_completed, counts.completed),
        ),
        (
            SidebarFilter::Paused,
            format!("{} ({})", s.sidebar.filter_paused, counts.paused),
        ),
    ];
    for (flt, label) in status_filters {
        let c = ctx.clone();
        let is_active = active_view == ActiveView::Tasks && active_filter == flt;
        sections.push(nav_item(label, is_active, move || {
            c.update_state(|st| {
                st.ui.active_view = ActiveView::Tasks;
                st.filter = flt.clone();
            });
        }));
    }

    // Categories
    if !st.categories.is_empty() {
        sections.push(divider());
        sections.push(muted_text(s.sidebar.section_categories));
        for cat in &st.categories {
            let count = counts.by_category.get(&cat.id).copied().unwrap_or(0);
            let flt = SidebarFilter::Category(cat.id.clone());
            let is_active = active_view == ActiveView::Tasks && active_filter == flt;
            let c = ctx.clone();
            sections.push(nav_item(
                format!("{} ({count})", cat.name),
                is_active,
                move || {
                    c.update_state(|st| {
                        st.ui.active_view = ActiveView::Tasks;
                        st.filter = flt.clone();
                    });
                },
            ));
        }
    }

    // Download Queues & Sync Queues
    if !st.queues.is_empty() {
        sections.push(divider());
        sections.push(muted_text(s.sidebar.section_queues));
        for q in &st.queues {
            let count = counts.by_queue.get(&q.queue_id).copied().unwrap_or(0);
            let flt = SidebarFilter::Queue(q.queue_id.clone());
            let is_active = active_view == ActiveView::Tasks && active_filter == flt;
            let c = ctx.clone();
            let prefix = match q.queue_type {
                QueueType::Sync => "↻ ",
                QueueType::Download => "↓ ",
            };
            sections.push(nav_item(
                format!("{prefix}{} ({count})", q.name),
                is_active,
                move || {
                    c.update_state(|st| {
                        st.ui.active_view = ActiveView::Tasks;
                        st.filter = flt.clone();
                    });
                },
            ));
        }
    }

    // Secondary domain views
    sections.push(divider());
    sections.push(muted_text(s.sidebar.section_tools));
    let nav_views = [
        (ActiveView::Scheduler, s.sidebar.nav_scheduler),
        (ActiveView::Grabber, s.sidebar.nav_grabber),
        (ActiveView::Publish, s.sidebar.nav_publish),
        (ActiveView::Accounts, s.sidebar.nav_accounts),
        (ActiveView::Settings, s.sidebar.nav_settings),
    ];
    for (view, label) in nav_views {
        let c = ctx.clone();
        sections.push(nav_item(label, active_view == view, move || {
            c.update_state(|st| st.ui.active_view = view);
        }));
    }

    // Pending Download Offers badge
    if !st.pending_offers.is_empty() {
        sections.push(divider());
        let first_id = st.pending_offers[0].offer_id.clone();
        let count = st.pending_offers.len();
        let c = ctx.clone();
        sections.push(status_badge(
            format!("{} ({count})", s.windows.offer_title),
            tokens.status_warning,
        ));
        sections.push(nav_item(s.windows.offer_title, false, move || {
            (c.host.open_child_window)(WindowKey::Offer(first_id.clone()));
        }));
    }

    // Grabber sidebar nav & quota gauge slots
    sections.push(sidebar_nav_node(ctx));
    sections.push(quota_gauge_node(ctx));

    vstack(sections, 4.0).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Stretch,
            gap: 4.0,
        })),
        width: Some(216.0),
        padding: Some(Insets::all(10.0)),
        overflow: Some(Overflow::Auto),
        background_color: Some(wb.sidebar_bg),
        border: Some(Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        }),
        ..Style::default()
    })
}
