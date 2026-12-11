pub mod columns_popover;
pub mod context_menu;
pub mod row;
pub mod table;

pub use context_menu::ContextMenuState;
pub use table::TaskTable;

use crate::i18n::{tr, Language};

/// Resolve localized label for any of the 13 canonical table column keys.
pub fn column_label(lang: Language, key: &str) -> &'static str {
    let t = &tr(lang).table;
    match key {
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
        _ => "",
    }
}
