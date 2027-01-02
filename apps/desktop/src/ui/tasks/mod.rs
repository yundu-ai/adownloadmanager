//! Primary task view coordinating the customizable action bar, column visibility popover,
//! 13-column virtualized `DataTable`, Forest & Pale-Lime Workbench view, and bottom `InspectorDrawer`.

pub mod columns_popover;
pub mod context_menu;
pub mod quota_gauge;
pub mod table;
pub mod toolbar_customizer;
pub mod workbench;

#[cfg(test)]
mod tests;

use adm_desktop_core::prefs::TaskViewMode;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_reactivity::Signal;
use ironside_widget::TableState;

use crate::context::AppCtx;
use crate::ui::inspector::InspectorDrawer;
use columns_popover::columns_popover_node;
use table::task_table_node;
use toolbar_customizer::task_toolbar_node;
use workbench::workbench_view_node;

pub use quota_gauge::quota_gauge_node;

#[derive(Clone)]
pub struct TasksArea {
    pub ctx: AppCtx,
    table_state: Signal<TableState>,
    scroll_y: Signal<f32>,
    columns_open: Signal<bool>,
    customizer_open: Signal<bool>,
    inspector: InspectorDrawer,
}

impl TasksArea {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            inspector: InspectorDrawer::new(ctx.clone()),
            ctx,
            table_state: Signal::new(TableState::new(Vec::new())),
            scroll_y: Signal::new(0.0),
            columns_open: Signal::new(false),
            customizer_open: Signal::new(false),
        }
    }
}

impl Component for TasksArea {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mode = self.ctx.state.get().ui.task_view_mode;
        let main_view = match mode {
            TaskViewMode::Table => task_table_node(&self.ctx, &self.table_state, &self.scroll_y),
            TaskViewMode::Workbench => workbench_view_node(&self.ctx, &self.inspector),
        };

        let top_area = WidgetNode::container(vec![
            task_toolbar_node(&self.ctx, &self.columns_open, &self.customizer_open),
            columns_popover_node(&self.ctx, &self.columns_open),
            main_view,
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            padding: Some(Insets::all(10.0)),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        });

        let mut children = vec![top_area];
        // Workbench already embeds the detail cards in its right column; only mount the
        // bottom InspectorDrawer in Table mode so nothing is duplicated.
        if mode == TaskViewMode::Table {
            children.push(WidgetNode::component(self.inspector.clone()));
        }

        WidgetNode::container(children)
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}
