use std::path::Path;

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
