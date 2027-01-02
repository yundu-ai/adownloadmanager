//! Forest & Pale-Lime semantic color tokens mapped from `apps/desktop/styles/input.css` onto
//! Ironside's runtime `ThemeTokens` / `ThemePalette` (Light / Dark / System + High-Contrast).

use adm_desktop_core::prefs::{DensityMode, ThemeMode as AdmThemeMode, VisualPreset};
use ironside_core::style::Color;
use ironside_widget::{
    ThemeMode as IronsideThemeMode, ThemePalette, ThemeTokens, set_custom_theme_palette,
    set_theme_mode,
};

/// Supplementary workbench/segment accent colors derived from the Forest & Pale-Lime palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmWorkbenchColors {
    pub sidebar_bg: Color,
    pub terminal_bg: Color,
    pub terminal_fg: Color,
    pub terminal_muted: Color,
    pub segment_done: Color,
    pub segment_active: Color,
    pub segment_steal: Color,
    pub segment_pending: Color,
}

impl AdmWorkbenchColors {
    pub fn for_dark(is_dark: bool, preset: VisualPreset) -> Self {
        if preset == VisualPreset::HighContrast {
            return if is_dark {
                Self {
                    sidebar_bg: Color::rgb(10, 10, 10),
                    terminal_bg: Color::rgb(0, 0, 0),
                    terminal_fg: Color::rgb(255, 255, 255),
                    terminal_muted: Color::rgb(210, 210, 210),
                    segment_done: Color::rgb(52, 211, 153),
                    segment_active: Color::rgb(250, 204, 21),
                    segment_steal: Color::rgb(163, 230, 53),
                    segment_pending: Color::rgb(64, 64, 64),
                }
            } else {
                Self {
                    sidebar_bg: Color::rgb(255, 255, 255),
                    terminal_bg: Color::rgb(245, 245, 245),
                    terminal_fg: Color::rgb(0, 0, 0),
                    terminal_muted: Color::rgb(45, 45, 45),
                    segment_done: Color::rgb(21, 128, 61),
                    segment_active: Color::rgb(180, 83, 9),
                    segment_steal: Color::rgb(77, 124, 15),
                    segment_pending: Color::rgb(212, 212, 212),
                }
            };
        }
        if is_dark {
            Self {
                sidebar_bg: Color::rgb(19, 34, 22),
                terminal_bg: Color::rgb(10, 19, 12),
                terminal_fg: Color::rgb(239, 247, 241),
                terminal_muted: Color::rgb(138, 156, 142),
                segment_done: Color::rgb(82, 199, 136),
                segment_active: Color::rgb(226, 183, 75),
                segment_steal: Color::rgb(201, 242, 119),
                segment_pending: Color::rgb(39, 64, 45),
            }
        } else {
            Self {
                sidebar_bg: Color::rgb(249, 251, 251),
                terminal_bg: Color::rgb(231, 239, 233),
                terminal_fg: Color::rgb(22, 46, 28),
                terminal_muted: Color::rgb(84, 108, 90),
                segment_done: Color::rgb(22, 134, 68),
                segment_active: Color::rgb(202, 138, 4),
                segment_steal: Color::rgb(132, 204, 22),
                segment_pending: Color::rgb(226, 232, 234),
            }
        }
    }
}

/// Parses `#rrggbb` or `#rgb` hex color strings into an opaque [`Color`].
pub fn parse_hex_color(raw: &str) -> Option<Color> {
    let s = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        return Some(Color::rgb(r, g, b));
    }
    if s.len() == 3 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let expand = |ch: &str| u8::from_str_radix(ch, 16).ok().map(|v| v * 17);
        return Some(Color::rgb(
            expand(&s[0..1])?,
            expand(&s[1..2])?,
            expand(&s[2..3])?,
        ));
    }
    None
}

fn darken(c: Color, delta: u8) -> Color {
    Color::rgb(
        c.r.saturating_sub(delta),
        c.g.saturating_sub(delta),
        c.b.saturating_sub(delta),
    )
}

fn contrast_on(c: Color) -> Color {
    let luma = (u32::from(c.r) * 299 + u32::from(c.g) * 587 + u32::from(c.b) * 114) / 1000;
    if luma > 160 {
        Color::rgb(16, 30, 19)
    } else {
        Color::rgb(255, 255, 255)
    }
}

fn apply_accent(mut tokens: ThemeTokens, accent: Option<Color>) -> ThemeTokens {
    if let Some(c) = accent {
        tokens.accent_primary = c;
        tokens.accent_hover = darken(c, 18);
        tokens.accent_active = darken(c, 36);
        tokens.border_focus = c;
        tokens.text_on_accent = contrast_on(c);
    }
    tokens
}

pub fn forest_light_tokens(accent: Option<Color>) -> ThemeTokens {
    apply_accent(
        ThemeTokens {
            surface_canvas: Color::rgb(255, 255, 255),
            surface_panel: Color::rgb(249, 251, 251),
            surface_control: Color::rgb(242, 245, 245),
            surface_popup: Color::rgb(255, 255, 255),
            text_primary: Color::rgb(15, 23, 28),
            text_muted: Color::rgb(106, 123, 129),
            text_title: Color::rgb(10, 18, 22),
            text_on_accent: Color::rgb(240, 253, 244),
            border_normal: Color::rgb(218, 226, 228),
            border_focus: Color::rgb(21, 128, 61),
            accent_primary: Color::rgb(21, 128, 61),
            accent_hover: Color::rgb(18, 110, 52),
            accent_active: Color::rgb(14, 92, 43),
            status_success: Color::rgb(22, 134, 68),
            status_warning: Color::rgb(202, 138, 4),
            status_danger: Color::rgb(220, 38, 38),
            disabled_bg: Color::rgb(226, 232, 234),
        },
        accent,
    )
}

pub fn forest_dark_tokens(accent: Option<Color>) -> ThemeTokens {
    apply_accent(
        ThemeTokens {
            surface_canvas: Color::rgb(16, 30, 19),
            surface_panel: Color::rgb(26, 43, 30),
            surface_control: Color::rgb(34, 56, 39),
            surface_popup: Color::rgb(24, 40, 28),
            text_primary: Color::rgb(248, 252, 249),
            text_muted: Color::rgb(161, 172, 163),
            text_title: Color::rgb(255, 255, 255),
            text_on_accent: Color::rgb(16, 30, 19),
            border_normal: Color::rgb(52, 74, 57),
            border_focus: Color::rgb(201, 242, 119),
            accent_primary: Color::rgb(201, 242, 119),
            accent_hover: Color::rgb(184, 228, 98),
            accent_active: Color::rgb(164, 210, 78),
            status_success: Color::rgb(82, 199, 136),
            status_warning: Color::rgb(226, 183, 75),
            status_danger: Color::rgb(235, 106, 91),
            disabled_bg: Color::rgb(46, 62, 50),
        },
        accent,
    )
}

pub fn high_contrast_light_tokens(accent: Option<Color>) -> ThemeTokens {
    apply_accent(
        ThemeTokens {
            surface_canvas: Color::rgb(255, 255, 255),
            surface_panel: Color::rgb(255, 255, 255),
            surface_control: Color::rgb(235, 235, 235),
            surface_popup: Color::rgb(255, 255, 255),
            text_primary: Color::rgb(0, 0, 0),
            text_muted: Color::rgb(38, 38, 38),
            text_title: Color::rgb(0, 0, 0),
            text_on_accent: Color::rgb(255, 255, 255),
            border_normal: Color::rgb(20, 20, 20),
            border_focus: Color::rgb(0, 0, 0),
            accent_primary: Color::rgb(21, 128, 61),
            accent_hover: Color::rgb(16, 104, 48),
            accent_active: Color::rgb(12, 82, 38),
            status_success: Color::rgb(21, 128, 61),
            status_warning: Color::rgb(161, 98, 7),
            status_danger: Color::rgb(185, 28, 28),
            disabled_bg: Color::rgb(212, 212, 212),
        },
        accent,
    )
}

pub fn high_contrast_dark_tokens(accent: Option<Color>) -> ThemeTokens {
    apply_accent(
        ThemeTokens {
            surface_canvas: Color::rgb(0, 0, 0),
            surface_panel: Color::rgb(12, 12, 12),
            surface_control: Color::rgb(36, 36, 36),
            surface_popup: Color::rgb(18, 18, 18),
            text_primary: Color::rgb(255, 255, 255),
            text_muted: Color::rgb(220, 220, 220),
            text_title: Color::rgb(255, 255, 255),
            text_on_accent: Color::rgb(0, 0, 0),
            border_normal: Color::rgb(230, 230, 230),
            border_focus: Color::rgb(52, 211, 153),
            accent_primary: Color::rgb(52, 211, 153),
            accent_hover: Color::rgb(38, 192, 136),
            accent_active: Color::rgb(24, 170, 118),
            status_success: Color::rgb(74, 222, 128),
            status_warning: Color::rgb(250, 204, 21),
            status_danger: Color::rgb(248, 113, 113),
            disabled_bg: Color::rgb(64, 64, 64),
        },
        accent,
    )
}

pub fn adm_theme_palette(preset: VisualPreset, accent_hex: &str) -> ThemePalette {
    let accent = parse_hex_color(accent_hex);
    match preset {
        VisualPreset::HighContrast => ThemePalette::new(
            high_contrast_light_tokens(accent),
            high_contrast_dark_tokens(accent),
        ),
        VisualPreset::Modern | VisualPreset::Classic => {
            ThemePalette::new(forest_light_tokens(accent), forest_dark_tokens(accent))
        }
    }
}

pub fn map_theme_mode(mode: AdmThemeMode) -> IronsideThemeMode {
    match mode {
        AdmThemeMode::Light => IronsideThemeMode::Light,
        AdmThemeMode::Dark => IronsideThemeMode::Dark,
        AdmThemeMode::System => IronsideThemeMode::System,
    }
}

/// Applies ADM's active theme mode, visual preset, and optional accent override to Ironside's
/// reactive runtime theme signal.
pub fn apply_adm_theme(mode: AdmThemeMode, preset: VisualPreset, accent_hex: &str) {
    set_custom_theme_palette(adm_theme_palette(preset, accent_hex));
    set_theme_mode(map_theme_mode(mode));
}

/// Resolves row height matching `apps/desktop/styles/input.css` density and preset rules.
pub fn row_height_for(density: DensityMode, preset: VisualPreset) -> f32 {
    if preset == VisualPreset::Classic {
        return 34.0;
    }
    match density {
        DensityMode::Compact => 34.0,
        DensityMode::Comfortable => 40.0,
        DensityMode::Spacious => 48.0,
    }
}
