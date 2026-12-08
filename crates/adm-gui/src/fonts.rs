use eframe::egui;
use std::sync::Arc;
use tracing::{info, warn};

/// Load a system CJK font (Microsoft YaHei / SimHei / SimSun on Windows) into `egui`
/// so Simplified Chinese text renders cleanly instead of missing-glyph boxes.
pub fn install_cjk_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
        r"C:\Windows\Fonts\msyhbd.ttc",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "cjk_system".to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk_system".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk_system".to_owned());
            ctx.set_fonts(fonts);
            info!(font = path, "loaded system CJK font for egui");
            return;
        }
    }
    warn!("no Windows CJK system font found; Chinese glyphs may not render");
}
