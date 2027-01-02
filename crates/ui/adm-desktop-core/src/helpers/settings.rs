use adm_ipc::{
    AntivirusPresetDto, ManualProxySpec, NativeHostStatusDto, REDACTED_SECRET, SiteRule,
};

pub const ACCENT_PRESETS: &[(&str, &str)] = &[
    ("Emerald", ""),
    ("Ocean", "#2563eb"),
    ("Indigo", "#4f46e5"),
    ("Violet", "#7c3aed"),
    ("Rose", "#e11d48"),
    ("Amber", "#d97706"),
    ("Teal", "#0d9488"),
];

pub const FONT_PRESETS: &[(&str, &str)] = &[
    ("System Default", ""),
    ("Inter", "Inter"),
    ("SF Pro Text", "SF Pro Text"),
    ("PingFang SC", "PingFang SC"),
    ("Microsoft YaHei UI", "Microsoft YaHei UI"),
    ("Segoe UI", "Segoe UI"),
    ("JetBrains Mono", "JetBrains Mono"),
];

pub const FORCE_HOTKEY_PRESETS: &[&str] = &["Alt+Shift", "Ctrl+Shift", "Ctrl+Alt", "Shift"];
pub const BYPASS_HOTKEY_PRESETS: &[&str] = &["Alt", "Ctrl", "Shift", "Del", "Ins", "Ctrl+Alt"];

pub const CANONICAL_BROWSERS: &[&str] = &["chrome", "edge", "brave", "opera", "firefox"];

/// Normalize a user-supplied hex accent color (`""` restores the built-in emerald semantic token).
pub fn normalize_hex_accent(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut expanded = String::with_capacity(7);
        expanded.push('#');
        for ch in hex.chars() {
            let lower = ch.to_ascii_lowercase();
            expanded.push(lower);
            expanded.push(lower);
        }
        return Some(expanded);
    }
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("#{}", hex.to_ascii_lowercase()));
    }
    None
}

/// Split comma, semicolon, or newline separated entries, deduplicating case-insensitively.
pub fn parse_list_tokens(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split([',', ';', '\n', '\r']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// Parse extensions (stripping optional leading `.` and lowercasing, preserving `*`).
pub fn parse_extensions_list(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in parse_list_tokens(raw) {
        let norm = if token == "*" {
            "*".to_string()
        } else {
            token.trim_start_matches('.').to_ascii_lowercase()
        };
        if !norm.is_empty() && !out.iter().any(|e| e == &norm) {
            out.push(norm);
        }
    }
    out
}

pub fn format_list_comma(items: &[String]) -> String {
    items.join(", ")
}

pub fn format_list_lines(items: &[String]) -> String {
    items.join("\n")
}

/// Validate a declarative Site Rules JSON string against `Vec<SiteRule>`.
pub fn validate_site_rules_json(raw: &str) -> Result<Vec<SiteRule>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("JSON array cannot be empty (use [] to clear rules)".to_string());
    }
    let rules = serde_json::from_str::<Vec<SiteRule>>(trimmed)
        .map_err(|e| format!("line {}, col {}: {}", e.line(), e.column(), e))?;
    for (idx, rule) in rules.iter().enumerate() {
        if rule.id.trim().is_empty() {
            return Err(format!("rule[{idx}] missing non-empty 'id'"));
        }
        if rule.name.trim().is_empty() {
            return Err(format!(
                "rule[{idx}] ('{}') missing non-empty 'name'",
                rule.id
            ));
        }
    }
    Ok(rules)
}

pub fn pretty_site_rules_json(rules: &[SiteRule]) -> String {
    serde_json::to_string_pretty(rules).unwrap_or_else(|_| "[]".to_string())
}

/// ADR-0005 password preservation helper:
/// when editing an item whose existing password is saved (`"***"` or non-empty) and the user leaves
/// the password field blank, preserve the redacted marker so `adm-daemon` keeps the stored secret.
pub fn resolve_password_edit(user_input: &str, existing_password: &str) -> String {
    if !user_input.is_empty() {
        user_input.to_string()
    } else if existing_password == REDACTED_SECRET || !existing_password.is_empty() {
        REDACTED_SECRET.to_string()
    } else {
        String::new()
    }
}

/// Return true if a password field holds a saved/redacted secret without exposing its plaintext.
pub fn has_saved_password(password: &str) -> bool {
    !password.is_empty()
}

/// Format a detected `AntivirusPresetDto` into a safe command template ready for `post_process_command`.
pub fn build_antivirus_command(preset: &AntivirusPresetDto) -> String {
    let exe = preset.executable_path.trim();
    let args = preset.args_template.trim();
    let quoted_exe = if exe.contains(' ') && !(exe.starts_with('"') && exe.ends_with('"')) {
        format!("\"{exe}\"")
    } else {
        exe.to_string()
    };
    if args.is_empty() {
        quoted_exe
    } else {
        format!("{quoted_exe} {args}")
    }
}

/// Normalize optional per-protocol proxy spec: returns `None` when host is blank.
pub fn normalize_optional_proxy_spec(spec: ManualProxySpec) -> Option<ManualProxySpec> {
    if spec.host.trim().is_empty() {
        None
    } else {
        Some(spec)
    }
}

/// Return display title for canonical browser slugs (`chrome`, `edge`, `brave`, `opera`, `firefox`).
pub fn browser_display_name(slug: &str) -> &'static str {
    match slug.trim().to_ascii_lowercase().as_str() {
        "chrome" => "Google Chrome",
        "edge" => "Microsoft Edge",
        "brave" => "Brave",
        "opera" => "Opera",
        "firefox" => "Mozilla Firefox",
        _ => "Browser",
    }
}

/// Merge daemon diagnostics browser list with the canonical 5 browsers so Opera & all 5 always render.
pub fn normalize_five_browser_rows(
    reported: Option<&[NativeHostStatusDto]>,
) -> Vec<NativeHostStatusDto> {
    CANONICAL_BROWSERS
        .iter()
        .map(|&slug| {
            reported
                .and_then(|list| {
                    list.iter()
                        .find(|row| row.browser.eq_ignore_ascii_case(slug))
                        .cloned()
                })
                .unwrap_or_else(|| NativeHostStatusDto {
                    browser: slug.to_string(),
                    installed: false,
                    manifest_path: String::new(),
                })
        })
        .collect()
}
