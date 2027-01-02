use super::settings::*;
use adm_ipc::{AntivirusPresetDto, REDACTED_SECRET};

#[test]
fn normalizes_valid_hex_accent_colors_and_rejects_invalid_strings() {
    assert_eq!(normalize_hex_accent(""), Some(String::new()));
    assert_eq!(normalize_hex_accent("   "), Some(String::new()));
    assert_eq!(normalize_hex_accent("#2563EB"), Some("#2563eb".into()));
    assert_eq!(normalize_hex_accent("0F8"), Some("#00ff88".into()));
    assert_eq!(normalize_hex_accent("#abc"), Some("#aabbcc".into()));
    assert_eq!(normalize_hex_accent("not-a-color"), None);
    assert_eq!(normalize_hex_accent("#12345"), None);
}

#[test]
fn parses_deduped_lists_and_extensions_cleanly() {
    assert_eq!(
        parse_list_tokens("*.a.com, b.com\n*.A.COM; https://host/path/*.bin"),
        vec!["*.a.com", "b.com", "https://host/path/*.bin"]
    );
    assert_eq!(
        parse_extensions_list(".MP4, mkv, .MP4, *, .SRT"),
        vec!["mp4", "mkv", "*", "srt"]
    );
}

#[test]
fn validates_site_rules_json_syntax_and_required_fields() {
    let valid = r#"[
        {
            "id": "demo-site",
            "name": "Demo Video",
            "host_patterns": ["*.demo.example"],
            "media_regexes": ["https://[^\"']+\\.m3u8"]
        }
    ]"#;
    let parsed = validate_site_rules_json(valid).expect("valid site rules");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "demo-site");
    assert!(parsed[0].enabled);

    assert!(validate_site_rules_json("").is_err());
    assert!(validate_site_rules_json("{not array}").is_err());
    assert!(validate_site_rules_json(r#"[{"id": "", "name": "Missing Id"}]"#).is_err());
    assert!(validate_site_rules_json(r#"[{"id": "x", "name": "   "}]"#).is_err());
}

#[test]
fn preserves_redacted_passwords_when_left_blank_during_edit() {
    assert_eq!(resolve_password_edit("", REDACTED_SECRET), REDACTED_SECRET);
    assert_eq!(resolve_password_edit("", "old-secret"), REDACTED_SECRET);
    assert_eq!(
        resolve_password_edit("new-secret", REDACTED_SECRET),
        "new-secret"
    );
    assert_eq!(resolve_password_edit("", ""), "");
}

#[test]
fn builds_quoted_antivirus_command_and_five_browser_list_including_opera() {
    let defender = AntivirusPresetDto {
        id: "windows_defender".into(),
        name: "Windows Defender".into(),
        executable_path: r"C:\Program Files\Windows Defender\MpCmdRun.exe".into(),
        args_template: r#"-Scan -ScanType 3 -File "{file}""#.into(),
    };
    assert_eq!(
        build_antivirus_command(&defender),
        r#""C:\Program Files\Windows Defender\MpCmdRun.exe" -Scan -ScanType 3 -File "{file}""#
    );

    let clam = AntivirusPresetDto {
        id: "clamav".into(),
        name: "ClamAV".into(),
        executable_path: "/usr/bin/clamscan".into(),
        args_template: r#"--no-summary "{file}""#.into(),
    };
    assert_eq!(
        build_antivirus_command(&clam),
        r#"/usr/bin/clamscan --no-summary "{file}""#
    );

    let rows = normalize_five_browser_rows(None);
    let slugs: Vec<&str> = rows.iter().map(|r| r.browser.as_str()).collect();
    assert_eq!(slugs, vec!["chrome", "edge", "brave", "opera", "firefox"]);
    assert_eq!(browser_display_name("opera"), "Opera");
}
