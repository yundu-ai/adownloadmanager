//! Sidebar Saved Grabber Projects list with quick run/stop, edit wizard, schedule, and delete.

use adm_desktop_core::state::{ActiveView, GrabberMode};
use adm_ipc::MessageBody;
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;

use crate::context::AppCtx;
use crate::ui::kit::{divider, hstack, muted_text, nav_item, subtle_button, vstack};

pub fn sidebar_nav_node(ctx: &AppCtx) -> WidgetNode {
    let st = ctx.state.get();
    let g = ctx.strings().grabber;
    let mut rows = vec![divider(), muted_text(g.sidebar_section_projects)];

    if st.grabber_projects.is_empty() {
        rows.push(muted_text(g.sidebar_empty_projects));
        return vstack(rows, 4.0);
    }

    for proj in &st.grabber_projects {
        let pid = proj.config.project_id.clone();
        let is_active = st.ui.active_view == ActiveView::Grabber
            && st.ui.grabber_project_id.as_deref() == Some(pid.as_str());
        let is_crawling = proj.state == "crawling";
        let label = if proj.config.name.is_empty() {
            proj.config.start_url.clone()
        } else {
            proj.config.name.clone()
        };

        let c_open = ctx.clone();
        let pid_open = pid.clone();
        let ipc_run = ctx.ipc.clone();
        let pid_run = pid.clone();
        let ipc_del = ctx.ipc.clone();
        let pid_del = pid.clone();

        rows.push(nav_item(
            format!("{label} ({})", proj.resources.len()),
            is_active,
            move || {
                c_open.update_state(|s| {
                    s.ui.active_view = ActiveView::Grabber;
                    s.ui.grabber_project_id = Some(pid_open.clone());
                    s.ui.grabber_mode = GrabberMode::Results;
                });
            },
        ));
        rows.push(hstack(
            vec![
                subtle_button(
                    if is_crawling {
                        g.ctx_stop_crawl
                    } else {
                        g.ctx_start_crawl
                    },
                    move || {
                        if is_crawling {
                            ipc_run.send(MessageBody::StopGrabberProject {
                                project_id: pid_run.clone(),
                            });
                        } else {
                            ipc_run.send(MessageBody::StartGrabberProject {
                                project_id: pid_run.clone(),
                            });
                        }
                    },
                ),
                subtle_button("×", move || {
                    ipc_del.send(MessageBody::DeleteGrabberProject {
                        project_id: pid_del.clone(),
                    });
                    ipc_del.send(MessageBody::ListGrabberProjects);
                }),
            ],
            4.0,
            FlexAlign::Start,
        ));
    }

    vstack(rows, 4.0)
}
