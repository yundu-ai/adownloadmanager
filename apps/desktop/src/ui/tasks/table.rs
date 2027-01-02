//! 13-column virtualized task `DataTable` with column-width persistence, sorting, multi-select,
//! and right-click context menu.

use adm_desktop_core::format::{
    format_bytes, format_duration, format_eta, format_local_timestamp, format_percent,
    format_speed, parent_dir_of,
};
use adm_desktop_core::i18n::{Language, Strings, localize_status};
use adm_desktop_core::state::{DesktopState, is_live_recording_task};
use adm_ipc::TaskStatusDto;
use ironside_core::component::WidgetNode;
use ironside_reactivity::Signal;
use ironside_widget::{DataTable, TableColumn, TableRowData, TableState};

use crate::context::AppCtx;
use crate::theme::row_height_for;
use crate::ui::tasks::columns_popover::{column_title, default_column_width};
use crate::ui::tasks::context_menu::{build_context_menu_items, dispatch_task_action};

pub fn format_task_cell(
    col: &str,
    task: &TaskStatusDto,
    st: &DesktopState,
    lang: Language,
    s: &'static Strings,
) -> String {
    match col {
        "filename" => {
            if is_live_recording_task(task) {
                format!("{} [{}]", task.filename, s.table.live_badge)
            } else if task.awaiting_address_refresh {
                format!("{} [{}]", task.filename, s.table.awaiting_refresh_badge)
            } else {
                task.filename.clone()
            }
        }
        "category" => {
            if task.category.is_empty() {
                "—".into()
            } else {
                task.category.clone()
            }
        }
        "queue" => st
            .queues
            .iter()
            .find(|q| q.queue_id == task.queue_id)
            .map(|q| q.name.clone())
            .unwrap_or_else(|| task.queue_id.clone()),
        "size" => match task.total_bytes {
            Some(total) => format!(
                "{} / {}",
                format_bytes(task.downloaded_bytes),
                format_bytes(total)
            ),
            None => format_bytes(task.downloaded_bytes),
        },
        "progress" => {
            if is_live_recording_task(task) {
                format_duration(task.recorded_duration_secs)
            } else {
                format_percent(task.downloaded_bytes, task.total_bytes, &task.status)
            }
        }
        "speed" => format_speed(task.speed_bps),
        "eta" => task
            .total_bytes
            .map(|t| format_eta(t.saturating_sub(task.downloaded_bytes), task.speed_bps))
            .unwrap_or_else(|| "—".into()),
        "status" => localize_status(lang, &task.status).to_string(),
        "created_at" => format_local_timestamp(task.created_at),
        "last_attempt_at" => task
            .last_attempt_at
            .map(format_local_timestamp)
            .unwrap_or_else(|| "—".into()),
        "save_path" => {
            let dir = parent_dir_of(&task.output_path);
            if dir.is_empty() { "—".into() } else { dir }
        }
        "referer" => task.referer.clone().unwrap_or_else(|| "—".into()),
        "description" => task.description.clone().unwrap_or_else(|| "—".into()),
        _ => String::new(),
    }
}

pub fn sync_table_columns(
    table_state: &Signal<TableState>,
    st: &DesktopState,
    s: &'static Strings,
) {
    let desired_ids = &st.prefs.visible_columns;
    let cur = table_state.get();
    let cur_ids: Vec<&str> = cur.columns.iter().map(|c| c.id.as_str()).collect();
    let target_ids: Vec<&str> = desired_ids.iter().map(String::as_str).collect();
    if cur_ids == target_ids && !cur.columns.is_empty() {
        // Also refresh titles if language changed.
        let titles_match = cur
            .columns
            .iter()
            .all(|c| c.title == column_title(&c.id, s));
        if titles_match {
            return;
        }
    }
    let cols = desired_ids
        .iter()
        .map(|col_id| {
            let width = st
                .prefs
                .column_widths
                .get(col_id)
                .map(|&w| w as f32)
                .unwrap_or_else(|| default_column_width(col_id));
            TableColumn::new(col_id.clone(), column_title(col_id, s), width)
                .min_width(64.0)
                .sortable(true)
        })
        .collect();
    let mut next = TableState::new(cols);
    next.selected_rows = st.selected_ids.iter().cloned().collect();
    table_state.set(next);
}

pub fn task_table_node(
    ctx: &AppCtx,
    table_state: &Signal<TableState>,
    scroll_y: &Signal<f32>,
) -> WidgetNode {
    let st = ctx.state.get();
    let s = ctx.strings();
    let lang = st.ui.language;
    sync_table_columns(table_state, &st, s);

    let visible = st.visible_tasks();
    let col_ids = &st.prefs.visible_columns;
    let rows: Vec<TableRowData> = visible
        .iter()
        .map(|task| {
            let cells = col_ids
                .iter()
                .map(|col| format_task_cell(col, task, &st, lang, s))
                .collect();
            TableRowData::new(task.task_id.clone(), cells)
        })
        .collect();

    let row_h = row_height_for(st.ui.density, st.ui.preset);
    let viewport_h = (ctx.viewport.get().height - 170.0).max(180.0);
    let ctx_action = ctx.clone();

    WidgetNode::component(
        DataTable::new(rows, table_state.clone(), row_h, viewport_h)
            .scroll_y(scroll_y.clone())
            .context_menu_items(build_context_menu_items(s))
            .on_context_action(move |row_id, action_id| {
                dispatch_task_action(&ctx_action, &row_id, &action_id);
            }),
    )
}
