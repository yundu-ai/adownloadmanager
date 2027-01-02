//! Root Ironside desktop shell component combining top bar, banners, sidebar, active domain view,
//! status bar, global keyboard shortcuts, external drop capture, and central modal dialog host.

pub mod banners;
pub mod sidebar;
pub mod status_bar;
pub mod top_bar;

#[cfg(test)]
mod tests;

use adm_desktop_core::native_ops::{extract_urls_from_drop_text, extract_urls_from_link_file};
use adm_desktop_core::state::{ActiveDialog, ActiveView};
use adm_ipc::MessageBody;
use ironside_core::component::{
    BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, Key,
    WidgetNode,
};
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::dialogs::DialogHost;
use crate::ui::grabber::GrabberWorkbench;
use crate::ui::publish::{AccountsWorkbench, PublishWorkbench};
use crate::ui::scheduler::SchedulerWorkbench;
use crate::ui::settings::SettingsCenter;
use crate::ui::tasks::TasksArea;
use banners::{transient_notice_node, update_banner_node};
use sidebar::sidebar_node;
use status_bar::status_bar_node;
use top_bar::top_bar_node;

pub struct ShellRoot {
    pub ctx: AppCtx,
    search_editor: Signal<TextEditor>,
    tasks: TasksArea,
    scheduler: SchedulerWorkbench,
    grabber: GrabberWorkbench,
    publish: PublishWorkbench,
    accounts: AccountsWorkbench,
    settings: SettingsCenter,
    dialog_host: DialogHost,
}

impl ShellRoot {
    pub fn new(ctx: AppCtx) -> Self {
        let initial_query = ctx.state.get().search_query.clone();
        Self {
            tasks: TasksArea::new(ctx.clone()),
            scheduler: SchedulerWorkbench::new(ctx.clone()),
            grabber: GrabberWorkbench::new(ctx.clone()),
            publish: PublishWorkbench::new(ctx.clone()),
            accounts: AccountsWorkbench::new(ctx.clone()),
            settings: SettingsCenter::new(ctx.clone()),
            dialog_host: DialogHost::new(ctx.clone()),
            ctx,
            search_editor: Signal::new(TextEditor::with_text(initial_query)),
        }
    }

    fn main_pane(&self, active_view: ActiveView) -> WidgetNode {
        let view_node = match active_view {
            ActiveView::Tasks => WidgetNode::component(self.tasks.clone()),
            ActiveView::Scheduler => WidgetNode::component(self.scheduler.clone()),
            ActiveView::Grabber => WidgetNode::component(self.grabber.clone()),
            ActiveView::Publish => WidgetNode::component(self.publish.clone()),
            ActiveView::Accounts => WidgetNode::component(self.accounts.clone()),
            ActiveView::Settings => WidgetNode::component(self.settings.clone()),
        };
        let tokens = current_theme_tokens();
        WidgetNode::container(vec![view_node, status_bar_node(&self.ctx)]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            background_color: Some(tokens.surface_canvas),
            ..Style::default()
        })
    }
}

impl Component for ShellRoot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        // Global external drop + keyboard shortcut handler.
        let app_ctx = self.ctx.clone();
        let search_sig = self.search_editor.clone();
        ctx.on_event(move |event| match event {
            Event::ExternalDrop(drop) => {
                let ExternalDropKind::Drop { payload, .. } = &drop.kind else {
                    return EventPropagation::Continue;
                };
                let urls: Vec<String> = match payload {
                    DropPayload::Url(u) => extract_urls_from_drop_text(u),
                    DropPayload::Text(t) => extract_urls_from_drop_text(t),
                    DropPayload::Files(files) => files
                        .iter()
                        .filter_map(|f| f.path.as_ref())
                        .flat_map(|p| extract_urls_from_link_file(p).unwrap_or_default())
                        .collect(),
                    _ => Vec::new(),
                };
                if urls.is_empty() {
                    return EventPropagation::Continue;
                }
                let joined = urls.join("\n");
                app_ctx.update_state(|st| {
                    st.ui.active_view = ActiveView::Tasks;
                    st.open_dialog(ActiveDialog::AddDownload {
                        initial_url: Some(joined),
                    });
                });
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                let snap = app_ctx.state.get();
                let has_dialog = snap.ui.active_dialog.is_some();
                let has_dup = !snap.pending_duplicates.is_empty();
                let in_tasks = snap.ui.active_view == ActiveView::Tasks;
                let has_ctrl_cmd = kb.modifiers.ctrl || kb.modifiers.meta;

                match &kb.key {
                    Key::Character(ch)
                        if ((has_ctrl_cmd && ch.eq_ignore_ascii_case("f"))
                            || (!has_ctrl_cmd && ch == "/"))
                            && !has_dialog
                            && !has_dup =>
                    {
                        app_ctx.update_state(|st| {
                            st.ui.active_view = ActiveView::Tasks;
                        });
                        let mut ed = search_sig.get();
                        ed.select_all();
                        search_sig.set(ed);
                        EventPropagation::Stop
                    }
                    Key::Character(ch)
                        if has_ctrl_cmd
                            && ch.eq_ignore_ascii_case("a")
                            && in_tasks
                            && !has_dialog
                            && !has_dup =>
                    {
                        app_ctx.update_state(|st| st.select_all_visible());
                        EventPropagation::Stop
                    }
                    Key::Delete if in_tasks && !has_dialog && !has_dup => {
                        let ids = snap.selected_ids.clone();
                        if !ids.is_empty() {
                            app_ctx.update_state(|st| {
                                st.open_dialog(ActiveDialog::DeleteTasks { task_ids: ids });
                            });
                            return EventPropagation::Stop;
                        }
                        EventPropagation::Continue
                    }
                    Key::Escape => {
                        if let Some(cd) = snap.power_countdown.as_ref() {
                            let cid = cd.countdown_id.clone();
                            app_ctx
                                .ipc
                                .send(MessageBody::CancelPowerAction { countdown_id: cid });
                            app_ctx.update_state(|st| st.power_countdown = None);
                            return EventPropagation::Stop;
                        }
                        if has_dialog {
                            app_ctx.update_state(|st| st.close_dialog());
                            return EventPropagation::Stop;
                        }
                        if snap.active_inspector_id.is_some() {
                            app_ctx.update_state(|st| st.active_inspector_id = None);
                            return EventPropagation::Stop;
                        }
                        if !snap.search_query.is_empty() {
                            search_sig.set(TextEditor::new());
                            app_ctx.update_state(|st| st.search_query.clear());
                            return EventPropagation::Stop;
                        }
                        EventPropagation::Continue
                    }
                    _ => EventPropagation::Continue,
                }
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let active_view = self.ctx.state.get().ui.active_view;

        let mut root_children = vec![top_bar_node(&self.ctx, &self.search_editor)];
        if let Some(banner) = update_banner_node(&self.ctx) {
            root_children.push(banner);
        }
        if let Some(notice) = transient_notice_node(&self.ctx) {
            root_children.push(notice);
        }

        let body =
            WidgetNode::container(vec![sidebar_node(&self.ctx), self.main_pane(active_view)])
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: 0.0,
                    })),
                    flex_grow: Some(1.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::default()
                });
        root_children.push(body);
        root_children.push(WidgetNode::component(self.dialog_host.clone()));

        WidgetNode::container(root_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            background_color: Some(tokens.surface_canvas),
            ..Style::default()
        })
    }
}
