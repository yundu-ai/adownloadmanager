//! Scheduler Workbench coordinating Download Queues, Sync Queues, Queue Files ordering,
//! schedule windows, completion actions, and Download Quota.

pub mod config_tab;
pub mod files_tab;
pub mod queue_list;
pub mod quota_panel;

#[cfg(test)]
mod tests;

use adm_desktop_core::state::SchedulerTab;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};

use crate::context::AppCtx;
use crate::ui::kit::{hstack, muted_text, nav_item, scroll_vstack, title_text, vstack};
use config_tab::{ScheduleDraft, schedule_tab_node};
use files_tab::files_tab_node;
use queue_list::{CreateQueueForm, queue_list_node};
use quota_panel::{QuotaDraft, quota_panel_node};

#[derive(Clone)]
pub struct SchedulerWorkbench {
    pub ctx: AppCtx,
    create_form: CreateQueueForm,
    schedule_draft: ScheduleDraft,
    quota_draft: QuotaDraft,
}

impl SchedulerWorkbench {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            create_form: CreateQueueForm::new(),
            schedule_draft: ScheduleDraft::new(),
            quota_draft: QuotaDraft::new(),
        }
    }
}

impl Component for SchedulerWorkbench {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let sc = self.ctx.strings().scheduler;
        let active_tab = st.ui.scheduler_tab;
        let selected_queue = st
            .ui
            .selected_scheduler_queue_id
            .as_ref()
            .and_then(|id| st.queues.iter().find(|q| &q.queue_id == id))
            .or_else(|| st.queues.first())
            .cloned();

        let tab_bar = hstack(
            vec![
                nav_item(sc.tab_schedule, active_tab == SchedulerTab::Schedule, {
                    let c = self.ctx.clone();
                    move || c.update_state(|s| s.ui.scheduler_tab = SchedulerTab::Schedule)
                }),
                nav_item(sc.tab_files, active_tab == SchedulerTab::Files, {
                    let c = self.ctx.clone();
                    move || c.update_state(|s| s.ui.scheduler_tab = SchedulerTab::Files)
                }),
                nav_item(sc.tab_quota, active_tab == SchedulerTab::Quota, {
                    let c = self.ctx.clone();
                    move || c.update_state(|s| s.ui.scheduler_tab = SchedulerTab::Quota)
                }),
            ],
            8.0,
            FlexAlign::Start,
        );

        let right_content = match active_tab {
            SchedulerTab::Quota => quota_panel_node(&self.ctx, &self.quota_draft),
            SchedulerTab::Files => match &selected_queue {
                Some(q) => files_tab_node(&self.ctx, q),
                None => muted_text(sc.files_empty_title),
            },
            SchedulerTab::Schedule => match &selected_queue {
                Some(q) => schedule_tab_node(&self.ctx, q, &self.schedule_draft),
                None => muted_text(sc.files_empty_title),
            },
        };

        let right_pane = scroll_vstack(vec![tab_bar, right_content], 10.0, None);

        vstack(
            vec![
                title_text(self.ctx.strings().views.scheduler_title, 16.0),
                hstack(
                    vec![queue_list_node(&self.ctx, &self.create_form), right_pane],
                    14.0,
                    FlexAlign::Start,
                )
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: 14.0,
                    })),
                    flex_grow: Some(1.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::default()
                }),
            ],
            10.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 10.0,
            })),
            flex_grow: Some(1.0),
            padding: Some(Insets::all(14.0)),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}
