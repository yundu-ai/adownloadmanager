//! Creator Publish Center (`PublishWorkbench`) displaying `PublishTask` list, status/platform
//! filters, retry/cancel/delete/manual-handoff controls, and remote result links.

use adm_desktop_core::state::{ActiveDialog, PublishDraftSeed};
use adm_desktop_core::updater::open_release_url;
use adm_ipc::{MessageBody, PublishPlatform, PublishTaskStatus};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_reactivity::Signal;
use ironside_widget::{ProgressBar, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, hstack, muted_text, nav_item, primary_button, scroll_vstack,
    status_badge, subtle_button, title_text, vstack,
};

#[derive(Clone)]
pub struct PublishWorkbench {
    pub ctx: AppCtx,
    platform_filter: Signal<Option<PublishPlatform>>,
    status_filter: Signal<Option<PublishTaskStatus>>,
}

impl PublishWorkbench {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            platform_filter: Signal::new(None),
            status_filter: Signal::new(None),
        }
    }
}

impl Component for PublishWorkbench {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let cs = self.ctx.strings().creator;
        let tokens = current_theme_tokens();
        let pfilter = self.platform_filter.get();
        let sfilter = self.status_filter.get();

        let c_new = self.ctx.clone();
        let c_dyn = self.ctx.clone();
        let header = card(
            vec![
                hstack(
                    vec![
                        vstack(
                            vec![title_text(cs.pub_title, 15.0), muted_text(cs.pub_desc)],
                            2.0,
                        ),
                        hstack(
                            vec![
                                primary_button(cs.pub_btn_new_draft, move || {
                                    c_new.update_state(|s| {
                                        s.open_dialog(ActiveDialog::PublishDraft(
                                            PublishDraftSeed::default(),
                                        ));
                                    });
                                }),
                                subtle_button(cs.pub_btn_new_dynamic, move || {
                                    c_dyn.update_state(|s| {
                                        s.open_dialog(ActiveDialog::PublishDraft(
                                            PublishDraftSeed {
                                                title: String::new(),
                                                ..PublishDraftSeed::default()
                                            },
                                        ));
                                    });
                                }),
                            ],
                            6.0,
                            FlexAlign::End,
                        ),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                hstack(
                    vec![
                        nav_item(cs.pub_filter_all, pfilter.is_none(), {
                            let s = self.platform_filter.clone();
                            move || s.set(None)
                        }),
                        nav_item(
                            cs.acc_platform_bili,
                            pfilter == Some(PublishPlatform::Bilibili),
                            {
                                let s = self.platform_filter.clone();
                                move || s.set(Some(PublishPlatform::Bilibili))
                            },
                        ),
                        nav_item(
                            cs.acc_platform_douyin,
                            pfilter == Some(PublishPlatform::Douyin),
                            {
                                let s = self.platform_filter.clone();
                                move || s.set(Some(PublishPlatform::Douyin))
                            },
                        ),
                        nav_item(
                            "Published",
                            sfilter == Some(PublishTaskStatus::Published),
                            {
                                let s = self.status_filter.clone();
                                move || {
                                    s.set(if s.get() == Some(PublishTaskStatus::Published) {
                                        None
                                    } else {
                                        Some(PublishTaskStatus::Published)
                                    });
                                }
                            },
                        ),
                        nav_item("Failed", sfilter == Some(PublishTaskStatus::Failed), {
                            let s = self.status_filter.clone();
                            move || {
                                s.set(if s.get() == Some(PublishTaskStatus::Failed) {
                                    None
                                } else {
                                    Some(PublishTaskStatus::Failed)
                                });
                            }
                        }),
                        nav_item(
                            "Manual",
                            sfilter == Some(PublishTaskStatus::PendingManual),
                            {
                                let s = self.status_filter.clone();
                                move || {
                                    s.set(if s.get() == Some(PublishTaskStatus::PendingManual) {
                                        None
                                    } else {
                                        Some(PublishTaskStatus::PendingManual)
                                    });
                                }
                            },
                        ),
                    ],
                    6.0,
                    FlexAlign::Start,
                ),
            ],
            8.0,
        );

        let filtered: Vec<_> = st
            .creator
            .publish_tasks
            .iter()
            .filter(|t| pfilter.is_none_or(|p| t.platform == p))
            .filter(|t| sfilter.is_none_or(|sf| t.status == sf))
            .collect();

        let mut rows = Vec::new();
        if filtered.is_empty() {
            rows.push(card(vec![muted_text(cs.pub_empty)], 6.0));
        } else {
            for task in filtered {
                let status_color = match task.status {
                    PublishTaskStatus::Published => tokens.status_success,
                    PublishTaskStatus::Failed => tokens.status_danger,
                    PublishTaskStatus::Uploading | PublishTaskStatus::Queued => {
                        tokens.accent_primary
                    }
                    PublishTaskStatus::PendingManual => tokens.status_warning,
                    PublishTaskStatus::Draft => tokens.text_muted,
                };

                let mut btns = Vec::new();
                if matches!(
                    task.status,
                    PublishTaskStatus::Uploading | PublishTaskStatus::Queued
                ) {
                    let ipc = self.ctx.ipc.clone();
                    let id = task.id.clone();
                    btns.push(subtle_button(cs.pub_btn_cancel, move || {
                        ipc.send(MessageBody::CancelPublishTask {
                            publish_task_id: id.clone(),
                        });
                    }));
                }
                if matches!(
                    task.status,
                    PublishTaskStatus::Failed | PublishTaskStatus::Draft
                ) {
                    let ipc = self.ctx.ipc.clone();
                    let id = task.id.clone();
                    btns.push(primary_button(cs.pub_btn_retry, move || {
                        ipc.send(MessageBody::RetryPublishTask {
                            publish_task_id: id.clone(),
                        });
                    }));
                }
                if task.status == PublishTaskStatus::PendingManual {
                    let ipc = self.ctx.ipc.clone();
                    let id = task.id.clone();
                    btns.push(subtle_button(cs.pub_btn_rehandoff, move || {
                        ipc.send(MessageBody::TriggerManualPublishHandoff {
                            publish_task_id: id.clone(),
                        });
                    }));
                }
                if let Some(ref url) = task.remote_url {
                    let u = url.clone();
                    btns.push(subtle_button(cs.pub_btn_open_remote, move || {
                        let _ = open_release_url(&u);
                    }));
                }
                let ipc_del = self.ctx.ipc.clone();
                let id_del = task.id.clone();
                btns.push(danger_button(cs.pub_btn_delete, move || {
                    ipc_del.send(MessageBody::DeletePublishTask {
                        publish_task_id: id_del.clone(),
                    });
                    ipc_del.send(MessageBody::ListPublishTasks);
                }));

                let mut item_nodes = vec![
                    hstack(
                        vec![
                            body_text(format!(
                                "{} · {} ({})",
                                task.title,
                                task.platform.as_str(),
                                task.account_alias
                            )),
                            status_badge(task.status.as_str(), status_color),
                        ],
                        8.0,
                        FlexAlign::SpaceBetween,
                    ),
                    WidgetNode::component(
                        ProgressBar::determinate(f32::from(task.progress_percent) / 100.0)
                            .width(360.0)
                            .height(6.0),
                    ),
                ];
                if let Some(ref url) = task.remote_url {
                    item_nodes.push(muted_text(url.clone()));
                }
                if let Some(ref err) = task.error_message {
                    item_nodes.push(muted_text(err.clone()));
                }
                item_nodes.push(hstack(btns, 6.0, FlexAlign::Start));
                rows.push(card(item_nodes, 6.0));
            }
        }

        vstack(vec![header, scroll_vstack(rows, 8.0, None)], 10.0).with_style(Style {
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
