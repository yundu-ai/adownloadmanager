use std::path::{Path, PathBuf};

/// Open the OS-native folder selection dialog (Windows / macOS / Linux).
pub fn pick_folder(initial: &str) -> Option<String> {
    let mut dialog = rfd::FileDialog::new();
    let trimmed = initial.trim();
    if !trimmed.is_empty() {
        let p = Path::new(trimmed);
        if p.is_dir() {
            dialog = dialog.set_directory(p);
        }
    }
    dialog.pick_folder().map(|p| p.display().to_string())
}

/// Open a native file chooser for `.txt` / `.ef2` batch import files.
pub fn pick_open_batch_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("ADM / IDM Batch (*.ef2, *.txt)", &["ef2", "txt"])
        .pick_file()
}

/// Open a native file save dialog for exporting tasks to `.ef2` or `.txt`.
pub fn pick_save_batch_file(default_name: &str, ext: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_file_name(default_name)
        .add_filter(&format!("Batch Export (*.{ext})"), &[ext])
        .save_file()
}
