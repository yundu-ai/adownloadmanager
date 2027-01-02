//! Customizable task action bar, Workbench/Table switcher, and toolbar item visibility popover.

use adm_desktop_core::prefs::{TaskViewMode, ALL_TOOLBAR_ITEMS};
use adm_desktop_core::state::{ActiveDialog, ActiveView, BatchIoTab};
use adm_ipc::MessageBody;
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::Checkbox;

use crate::context::AppCtx;
use crate::ui::kit::{auto_grid, card, hstack, subtle_button, title_text, vstack};
use crate::ui::tasks::context_menu::{
    dispatch_task_action, ACT_DELETE, ACT_INSPECT, ACT_PAUSE, ACT_PROGRESS_WIN, ACT_RESUME,
};

fn toolbar_item_label<'a>(item: &'a str, s: &'static adm_desktop_core::i18n::Strings) -> &'a str {
    match item {
        "add_url" => s.top_bar.new_download,
        "add_media" => s.top_bar.new_stream,
        "batch_pattern" => s.top_bar.batch_pattern,
        "batch_clipboard" => s.top_bar.batch_io,
        "grabber" => s.top_bar.site_grabber,
        "resume" => s.top_bar.resume_selected,
        "pause" => s.top_bar.pause_selected,
        "stop_all" => s.top_bar.stop_all,
        "clear_completed" => s.top_bar.clear_completed,
        "delete_selected" => s.top_bar.delete_selected,
        _ => item,
    }
}

pub fn task_toolbar_node(
    ctx: &AppCtx,
    columns_open: &Signal<bool>,
    customizer_open: &Signal<bool>,
) -> WidgetNode {
    let st = ctx.state.get();
    let s = ctx.strings();
    let first_selected = st.selected_ids.first().cloned();
    let view_mode = st.ui.task_view_mode;

    let mut left_buttons = Vec::new();
    for item in &st.prefs.toolbar_items {
        // These global actions already live in the top bar / sidebar; skip duplicates here.
        if matches!(
            item.as_str(),
            "add_url" | "add_media" | "batch_pattern" | "batch_clipboard" | "stop_all" | "grabber"
        ) {
            continue;
        }
        let label = toolbar_item_label(item, s);
        let c = ctx.clone();
        let sel = first_selected.clone();
        let key = item.clone();
        left_buttons.push(subtle_button(label, move || match key.as_str() {
            "add_url" => c.update_state(|st| {
                st.open_dialog(ActiveDialog::AddDownload { initial_url: None });
            }),
            "add_media" => c.update_state(|st| {
                st.open_dialog(ActiveDialog::AddMedia { initial_url: None });
            }),
            "batch_pattern" => c.update_state(|st| {
                st.open_dialog(ActiveDialog::BatchIo {
                    initial_tab: BatchIoTab::Pattern,
                });
            }),
            "batch_clipboard" => c.update_state(|st| {
                st.open_dialog(ActiveDialog::ClipboardImport);
            }),
            "grabber" => c.update_state(|st| st.ui.active_view = ActiveView::Grabber),
            "resume" => {
                if let Some(ref id) = sel {
                    dispatch_task_action(&c, id, ACT_RESUME);
                }
            }
            "pause" => {
                if let Some(ref id) = sel {
                    dispatch_task_action(&c, id, ACT_PAUSE);
                }
            }
            "stop_all" => c.ipc.send_and_refresh_tasks(MessageBody::PauseAllTasks),
            "clear_completed" => {
                c.ipc
                    .send_and_refresh_tasks(MessageBody::ClearCompletedTasks {
                        delete_files: false,
                    });
            }
            "delete_selected" => {
                if let Some(ref id) = sel {
                    dispatch_task_action(&c, id, ACT_DELETE);
                }
            }
            _ => {}
        }));
    }

    if let Some(sel_id) = first_selected {
        let c_ins = ctx.clone();
        let id_ins = sel_id.clone();
        left_buttons.push(subtle_button(s.inspector.title, move || {
            dispatch_task_action(&c_ins, &id_ins, ACT_INSPECT);
        }));
        let c_prog = ctx.clone();
        left_buttons.push(subtle_button(
            s.context_menu.open_progress_window,
            move || {
                dispatch_task_action(&c_prog, &sel_id, ACT_PROGRESS_WIN);
            },
        ));
    }

    let c_mode = ctx.clone();
    let mode_label = match view_mode {
        TaskViewMode::Workbench => match st.ui.language {
            adm_desktop_core::i18n::Language::ZhCn => "表格视图",
            adm_desktop_core::i18n::Language::En => "Table View",
        },
        TaskViewMode::Table => match st.ui.language {
            adm_desktop_core::i18n::Language::ZhCn => "工作台视图",
            adm_desktop_core::i18n::Language::En => "Workbench",
        },
    };
    let col_sig = columns_open.clone();
    let cust_sig = customizer_open.clone();
    left_buttons.push(subtle_button(mode_label, move || {
        c_mode.update_state(|st| {
            st.ui.task_view_mode = st.ui.task_view_mode.toggle();
            st.prefs.task_view_mode = st.ui.task_view_mode;
        });
        c_mode.save_ui_prefs();
    }));
    left_buttons.push(subtle_button(s.table.customize_columns, move || {
        col_sig.set(!col_sig.get());
    }));
    left_buttons.push(subtle_button(s.top_bar.customize_toolbar, move || {
        cust_sig.set(!cust_sig.get());
    }));

    // Ironside's flex layout has no wrapping, so a single row with SpaceBetween
    // overlapped buttons whenever the pane was narrower than their combined width.
    // An auto-fit grid keeps every button readable and reflows to extra rows instead.
    let mut children = vec![auto_grid(120.0, left_buttons, 6.0)];

    if customizer_open.get() {
        let ctx_reset = ctx.clone();
        let close_sig = customizer_open.clone();
        let active_items = st.prefs.toolbar_items.clone();
        let mut checks = Vec::new();
        for &item in ALL_TOOLBAR_ITEMS {
            let checked = Signal::new(active_items.iter().any(|k| k == item));
            let c = ctx.clone();
            let k = item.to_string();
            checks.push(WidgetNode::component(
                Checkbox::new(toolbar_item_label(item, s), checked).on_change(move |_| {
                    c.update_state(|st| {
                        st.prefs.toggle_toolbar_item(&k);
                    });
                    c.save_ui_prefs();
                }),
            ));
        }
        let mut panel_rows = vec![hstack(
            vec![
                title_text(s.top_bar.customize_toolbar, 13.0),
                hstack(
                    vec![
                        subtle_button(s.top_bar.reset_defaults, move || {
                            ctx_reset.update_state(|st| st.prefs.reset_toolbar());
                            ctx_reset.save_ui_prefs();
                        }),
                        subtle_button("×", move || close_sig.set(false)),
                    ],
                    6.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        )];
        while !checks.is_empty() {
            let take = checks.len().min(5);
            let row: Vec<WidgetNode> = checks.drain(..take).collect();
            panel_rows.push(hstack(row, 10.0, FlexAlign::Start));
        }
        children.push(card(panel_rows, 8.0));
    }

    vstack(children, 6.0)
}
