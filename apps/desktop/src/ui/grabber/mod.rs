//! Site Grabber Workbench coordinating the 4-Step Wizard and Tree/Flat/Thumbnails Results views.

pub mod nav;
pub mod results;
pub mod thumbnails;
pub mod wizard;

#[cfg(test)]
mod tests;

use adm_desktop_core::state::GrabberMode;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};

use crate::context::AppCtx;
use crate::ui::kit::{
    hstack, muted_text, nav_item, primary_button, scroll_vstack, title_text, vstack,
};
use results::{GrabberResultsState, results_node};
use wizard::{GrabberWizardDraft, wizard_node};

pub use nav::sidebar_nav_node;

#[derive(Clone)]
pub struct GrabberWorkbench {
    pub ctx: AppCtx,
    wizard_draft: GrabberWizardDraft,
    results_state: GrabberResultsState,
}

impl GrabberWorkbench {
    pub fn new(ctx: AppCtx) -> Self {
        let dir = ctx.state.get().settings.download_dir.clone();
        Self {
            ctx,
            wizard_draft: GrabberWizardDraft::new(dir),
            results_state: GrabberResultsState::new(),
        }
    }
}

impl Component for GrabberWorkbench {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let g = self.ctx.strings().grabber;
        let mode = st.ui.grabber_mode;
        let active_proj = st
            .ui
            .grabber_project_id
            .as_ref()
            .and_then(|id| {
                st.grabber_projects
                    .iter()
                    .find(|p| &p.config.project_id == id)
            })
            .or_else(|| st.grabber_projects.first())
            .cloned();

        let header = hstack(
            vec![
                vstack(
                    vec![
                        title_text(self.ctx.strings().views.grabber_title, 16.0),
                        muted_text(self.ctx.strings().views.grabber_desc),
                    ],
                    2.0,
                ),
                hstack(
                    vec![
                        nav_item(g.mode_wizard, mode == GrabberMode::Wizard, {
                            let c = self.ctx.clone();
                            move || c.update_state(|s| s.ui.grabber_mode = GrabberMode::Wizard)
                        }),
                        nav_item(g.mode_results, mode == GrabberMode::Results, {
                            let c = self.ctx.clone();
                            move || c.update_state(|s| s.ui.grabber_mode = GrabberMode::Results)
                        }),
                        primary_button(g.new_project_btn, {
                            let c = self.ctx.clone();
                            let d = self.wizard_draft.clone();
                            move || {
                                let dir = c.state.get().settings.download_dir.clone();
                                let fresh = adm_ipc::GrabberProjectConfigDto {
                                    target_dir: dir,
                                    ..adm_ipc::GrabberProjectConfigDto::default()
                                };
                                d.load_config(fresh);
                                c.update_state(|s| {
                                    s.ui.grabber_mode = GrabberMode::Wizard;
                                    s.ui.grabber_step = 1;
                                });
                            }
                        }),
                    ],
                    6.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        );

        let body = match (mode, active_proj) {
            (GrabberMode::Results, Some(proj)) => {
                results_node(&self.ctx, &proj, &self.results_state)
            }
            _ => wizard_node(&self.ctx, &self.wizard_draft),
        };

        vstack(vec![header, scroll_vstack(vec![body], 10.0, None)], 10.0).with_style(Style {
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
