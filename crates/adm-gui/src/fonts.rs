use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

const CJK_FONT_NAME: &str = "cjk_system";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FontCandidate {
    pub path: PathBuf,
    pub index: u32,
}

impl FontCandidate {
    fn new(path: impl Into<PathBuf>, index: u32) -> Self {
        Self {
            path: path.into(),
            index,
        }
    }
}

/// Load a system CJK font into `egui` so Simplified Chinese text renders cleanly
/// instead of missing-glyph boxes across Windows, macOS, and Linux.
pub fn install_cjk_fonts(ctx: &egui::Context) {
    if let Some((fonts, loaded)) = build_cjk_font_definitions() {
        ctx.set_fonts(fonts);
        info!(
            font = %loaded.path.display(),
            face_index = loaded.index,
            "loaded system CJK font for egui"
        );
    } else {
        warn!("no compatible system CJK font found; Chinese glyphs may not render");
    }
}

pub(crate) fn build_cjk_font_definitions() -> Option<(egui::FontDefinitions, FontCandidate)> {
    for candidate in platform_cjk_candidates() {
        if let Some(fonts) = try_load_candidate(&candidate) {
            return Some((fonts, candidate));
        }
    }
    None
}

fn try_load_candidate(candidate: &FontCandidate) -> Option<egui::FontDefinitions> {
    let bytes = std::fs::read(&candidate.path).ok()?;
    if !has_supported_outlines(&bytes, candidate.index) {
        return None;
    }
    Some(apply_cjk_font(bytes, candidate.index))
}

pub(crate) fn apply_cjk_font(bytes: Vec<u8>, face_index: u32) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let mut font_data = egui::FontData::from_owned(bytes);
    font_data.index = face_index;
    fonts
        .font_data
        .insert(CJK_FONT_NAME.to_owned(), Arc::new(font_data));

    // Keep egui's primary Latin font first so line metrics stay uniform across OSes,
    // and insert the system CJK font immediately after it (before emoji fallbacks).
    let proportional = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    let prop_pos = proportional.len().min(1);
    proportional.insert(prop_pos, CJK_FONT_NAME.to_owned());

    let monospace = fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default();
    let mono_pos = monospace.len().min(2);
    monospace.insert(mono_pos, CJK_FONT_NAME.to_owned());

    fonts
}

/// Validate that `(bytes, face_index)` points to a TrueType/OpenType face with
/// `glyf`, `CFF `, or `CFF2` outlines and valid `unitsPerEm` so `ab_glyph`/`epaint`
/// can parse and rasterize it without panicking or rendering blank glyphs
/// (e.g. Apple's proprietary `hvgl`-only `PingFangUI.ttc` on newer macOS).
pub(crate) fn has_supported_outlines(bytes: &[u8], face_index: u32) -> bool {
    let Some(table_offset) = resolve_face_offset(bytes, face_index) else {
        return false;
    };

    let Some(sfnt) = bytes.get(table_offset..table_offset + 4) else {
        return false;
    };
    if sfnt != [0x00, 0x01, 0x00, 0x00] && sfnt != b"OTTO" && sfnt != b"true" {
        return false;
    }

    let Some(num_tables) = read_u16_be(bytes, table_offset + 4).map(usize::from) else {
        return false;
    };

    let mut has_head = false;
    let mut has_hhea = false;
    let mut has_maxp = false;
    let mut has_cmap = false;
    let mut has_outline = false;
    let mut valid_upem = false;

    for i in 0..num_tables {
        let Some(rec) = table_offset
            .checked_add(12)
            .and_then(|base| base.checked_add(i.checked_mul(16)?))
        else {
            return false;
        };
        let Some(tag) = bytes.get(rec..rec + 4) else {
            return false;
        };
        let Some(t_off) = read_u32_be(bytes, rec + 8).map(|v| v as usize) else {
            return false;
        };
        let Some(t_len) = read_u32_be(bytes, rec + 12).map(|v| v as usize) else {
            return false;
        };
        if t_off.checked_add(t_len).is_none_or(|end| end > bytes.len()) {
            return false;
        }

        match tag {
            b"head" => {
                has_head = t_len >= 54;
                if let Some(upem) = read_u16_be(bytes, t_off + 18) {
                    valid_upem = (16..=16384).contains(&upem);
                }
            }
            b"hhea" => has_hhea = t_len >= 36,
            b"maxp" => has_maxp = t_len >= 6,
            b"cmap" => has_cmap = t_len >= 4,
            b"glyf" | b"CFF " | b"CFF2" => has_outline = t_len > 0,
            _ => {}
        }
    }

    has_head && has_hhea && has_maxp && has_cmap && has_outline && valid_upem
}

fn resolve_face_offset(bytes: &[u8], face_index: u32) -> Option<usize> {
    if bytes.get(0..4) == Some(b"ttcf") {
        let num_fonts = read_u32_be(bytes, 8)?;
        if face_index >= num_fonts {
            return None;
        }
        let pos = 12usize.checked_add((face_index as usize).checked_mul(4)?)?;
        Some(read_u32_be(bytes, pos)? as usize)
    } else if face_index == 0 {
        Some(0)
    } else {
        None
    }
}

fn read_u16_be(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(slice))
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(slice))
}

#[cfg(target_os = "macos")]
fn platform_cjk_candidates() -> Vec<FontCandidate> {
    vec![
        // Heiti SC Medium (OS/2 weight 400 Regular, TrueType glyf, tight line_gap matching egui).
        FontCandidate::new("/System/Library/Fonts/STHeiti Medium.ttc", 1),
        FontCandidate::new("/System/Library/Fonts/STHeiti Light.ttc", 1),
        // Hiragino Sans GB W3 (OpenType CFF, Simplified Chinese sans-serif).
        FontCandidate::new("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        // Legacy macOS (10.11-14) PingFang SC Regular.
        FontCandidate::new("/System/Library/Fonts/PingFang.ttc", 2),
        FontCandidate::new("/System/Library/Fonts/PingFang.ttc", 0),
        // Universal fallbacks.
        FontCandidate::new("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
        FontCandidate::new("/Library/Fonts/Arial Unicode.ttf", 0),
        FontCandidate::new("/System/Library/Fonts/Supplemental/Songti.ttc", 6),
    ]
}

#[cfg(target_os = "windows")]
fn platform_cjk_candidates() -> Vec<FontCandidate> {
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let fonts_dir = windir.join("Fonts");
    [
        ("msyh.ttc", 0),
        ("msyh.ttf", 0),
        ("Deng.ttf", 0),
        ("simhei.ttf", 0),
        ("simsun.ttc", 0),
        ("msyhbd.ttc", 0),
    ]
    .into_iter()
    .map(|(file, index)| FontCandidate::new(fonts_dir.join(file), index))
    .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_cjk_candidates() -> Vec<FontCandidate> {
    let mut candidates = query_fontconfig_zh_cn();

    let static_candidates = [
        // Debian / Ubuntu
        ("/usr/share/fonts/opentype/noto/NotoSansCJKsc-Regular.otf", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 0),
        // Fedora / RHEL / Rocky / Alma (VF CFF2 and legacy static)
        ("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc", 2),
        ("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc", 0),
        ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 0),
        // Arch / Manjaro / openSUSE / Alpine
        ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/adobe-source-han-sans/SourceHanSansCN-Regular.otf", 0),
        ("/usr/share/fonts/opentype/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/truetype/NotoSansCJK-Regular.ttc", 2),
        ("/usr/share/fonts/noto/NotoSansCJK-Regular.ttc", 2),
        // WenQuanYi / Droid / AR PL fallbacks
        ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
        ("/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc", 0),
        ("/usr/share/fonts/wqy-microhei-fonts/wqy-microhei.ttc", 0),
        ("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc", 0),
        ("/usr/share/fonts/wenquanyi/wqy-zenhei/wqy-zenhei.ttc", 0),
        ("/usr/share/fonts/wqy-zenhei-fonts/wqy-zenhei.ttc", 0),
        ("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf", 0),
        ("/usr/share/fonts/truetype/arphic/uming.ttc", 0),
    ];

    for (path, index) in static_candidates {
        let candidate = FontCandidate::new(path, index);
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

#[cfg(all(unix, not(target_os = "macos")))]
fn query_fontconfig_zh_cn() -> Vec<FontCandidate> {
    let list_stdout = run_fontconfig(&["fc-list", ":lang=zh-cn", "-f", "%{file}\t%{index}\n"]);
    if list_stdout.is_empty() {
        return Vec::new();
    }
    let match_stdout = run_fontconfig(&[
        "fc-match",
        "-s",
        "-f",
        "%{file}\t%{index}\n",
        "sans-serif:lang=zh-cn",
    ]);

    parse_fontconfig_candidates(&match_stdout, &list_stdout)
        .into_iter()
        .filter(|c| c.path.exists())
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_fontconfig(argv: &[&str]) -> String {
    let Some((cmd, args)) = argv.split_first() else {
        return String::new();
    };
    let Ok(output) = std::process::Command::new(cmd).args(args).output() else {
        return String::new();
    };
    if !output.status.success() {
        return String::new();
    }
    String::from_utf8(output.stdout).unwrap_or_default()
}

/// Merge `fc-match -s` priority ordering with `fc-list :lang=zh-cn` coverage so
/// Latin-only fallback fonts are ignored and fontconfig's upper-16-bit variable-font
/// named-instance bits are masked off to obtain the real TTC face index.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
pub(crate) fn parse_fontconfig_candidates(
    fc_match_stdout: &str,
    fc_list_stdout: &str,
) -> Vec<FontCandidate> {
    use std::collections::HashSet;

    let fc_list_entries: Vec<FontCandidate> = fc_list_stdout
        .lines()
        .filter_map(parse_fontconfig_line)
        .collect();
    if fc_list_entries.is_empty() {
        return Vec::new();
    }

    let zh_cn_files: HashSet<PathBuf> = fc_list_entries.iter().map(|c| c.path.clone()).collect();
    let mut ordered = Vec::new();

    for candidate in fc_match_stdout.lines().filter_map(parse_fontconfig_line) {
        if zh_cn_files.contains(&candidate.path) && !ordered.contains(&candidate) {
            ordered.push(candidate);
        }
    }
    for candidate in fc_list_entries {
        if !ordered.contains(&candidate) {
            ordered.push(candidate);
        }
    }
    ordered
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_fontconfig_line(line: &str) -> Option<FontCandidate> {
    let (raw_path, raw_index) = line.rsplit_once('\t')?;
    let path = raw_path.trim();
    if path.is_empty() {
        return None;
    }
    // Fontconfig encodes variable-font named instance IDs in bits 16..31.
    let face_index = raw_index.trim().parse::<u32>().unwrap_or(0) & 0xFFFF;
    Some(FontCandidate::new(path, face_index))
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;

