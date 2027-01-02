//! Column visibility customizer panel covering all 13 canonical task table columns.

use adm_desktop_core::i18n::Strings;
use adm_desktop_core::prefs::ALL_TABLE_COLUMNS;
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::Checkbox;

use crate::context::AppCtx;
use crate::ui::kit::{card, hstack, subtle_button, title_text};

pub fn column_title<'a>(col: &'a str, s: &'static Strings) -> &'a str {
    let t = &s.table;
    match col {
        "filename" => t.col_filename,
        "category" => t.col_category,
        "queue" => t.col_queue,
        "size" => t.col_size,
        "progress" => t.col_progress,
        "speed" => t.col_speed,
        "eta" => t.col_eta,
        "status" => t.col_status,
        "created_at" => t.col_created_at,
        "last_attempt_at" => t.col_last_attempt_at,
        "save_path" => t.col_save_path,
        "referer" => t.col_referer,
        "description" => t.col_description,
        _ => col,
    }
}

pub fn default_column_width(col: &str) -> f32 {
    match col {
        "filename" => 260.0,
        "category" | "queue" => 104.0,
        "size" | "speed" | "eta" | "status" => 96.0,
        "progress" => 88.0,
        "created_at" | "last_attempt_at" => 138.0,
        "save_path" | "referer" | "description" => 180.0,
        _ => 110.0,
    }
}

pub fn columns_popover_node(ctx: &AppCtx, open: &Signal<bool>) -> WidgetNode {
    if !open.get() {
        return WidgetNode::empty();
    }
    let st = ctx.state.get();
    let s = ctx.strings();
    let visible = st.prefs.visible_columns.clone();

    let ctx_reset = ctx.clone();
    let open_close = open.clone();
    let mut rows = vec![hstack(
        vec![
            title_text(s.table.customize_columns, 13.0),
            hstack(
                vec![
                    subtle_button(s.table.reset_columns, move || {
                        ctx_reset.update_state(|st| st.prefs.reset_table_columns());
                        ctx_reset.save_ui_prefs();
                    }),
                    subtle_button("×", move || open_close.set(false)),
                ],
                6.0,
                FlexAlign::End,
            ),
        ],
        8.0,
        FlexAlign::SpaceBetween,
    )];

    let mut chips = Vec::new();
    for &col in ALL_TABLE_COLUMNS {
        let checked = Signal::new(visible.iter().any(|c| c == col));
        let c = ctx.clone();
        let col_key = col.to_string();
        chips.push(WidgetNode::component(
            Checkbox::new(column_title(col, s), checked).on_change(move |_| {
                c.update_state(|st| {
                    st.prefs.toggle_column_visibility(&col_key);
                });
                c.save_ui_prefs();
            }),
        ));
    }
    while !chips.is_empty() {
        let take = chips.len().min(5);
        let row: Vec<WidgetNode> = chips.drain(..take).collect();
        rows.push(hstack(row, 10.0, FlexAlign::Start));
    }

    card(rows, 8.0)
}
