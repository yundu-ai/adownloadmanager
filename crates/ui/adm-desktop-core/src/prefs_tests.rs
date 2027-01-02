use super::prefs::*;

#[test]
fn roundtrips_ui_prefs_to_disk_and_handles_corrupt_json() {
    let dir = std::env::temp_dir().join(format!("adm_prefs_test_{}", uuid::Uuid::new_v4()));
    let path = dir.join(PREFS_FILENAME);

    let initial = load_from_path(&path);
    assert_eq!(initial, DesktopUiPrefs::default());

    let mut custom = DesktopUiPrefs::default();
    custom.theme = ThemeMode::Dark;
    custom.preset = VisualPreset::HighContrast;
    custom.density = DensityMode::Compact;
    custom.sidebar_collapsed = true;
    custom.reduced_motion = true;
    custom.language = "en".into();
    custom.show_complete_window = false;
    custom.progress_start_minimized = true;
    custom.last_update_check_unix = Some(1_760_000_123);
    custom.column_widths.insert("filename".into(), 320);
    custom.push_url_history("https://example.com/a.zip");
    custom.push_url_history("https://example.com/b.iso");
    custom.push_url_history("https://example.com/a.zip");

    save_to_path(&path, &custom).unwrap();
    let reloaded = load_from_path(&path);
    assert_eq!(reloaded, custom);
    assert_eq!(
        reloaded.url_history,
        vec![
            "https://example.com/a.zip".to_string(),
            "https://example.com/b.iso".to_string(),
        ]
    );

    std::fs::write(&path, "{ invalid json").unwrap();
    assert_eq!(load_from_path(&path), DesktopUiPrefs::default());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn theme_cycles_system_light_dark() {
    assert_eq!(ThemeMode::System.cycle(), ThemeMode::Light);
    assert_eq!(ThemeMode::Light.cycle(), ThemeMode::Dark);
    assert_eq!(ThemeMode::Dark.cycle(), ThemeMode::System);
}

#[test]
fn table_columns_support_all_13_toggle_width_reorder_and_reset() {
    let mut prefs = DesktopUiPrefs::default();
    assert_eq!(ALL_TABLE_COLUMNS.len(), 13);
    assert_eq!(prefs.normalized_column_order().len(), 13);

    // Filename stays locked visible
    prefs.toggle_column_visibility("filename");
    assert!(prefs.is_column_visible("filename"));

    // Toggle additional columns on/off
    assert!(!prefs.is_column_visible("referer"));
    prefs.toggle_column_visibility("referer");
    assert!(prefs.is_column_visible("referer"));
    prefs.toggle_column_visibility("description");
    assert!(prefs.is_column_visible("description"));
    prefs.toggle_column_visibility("category");
    assert!(!prefs.is_column_visible("category"));

    // Reorder columns via move & drag target
    prefs.reorder_column("referer", "queue");
    let order = prefs.normalized_column_order();
    let ref_pos = order.iter().position(|c| c == "referer").unwrap();
    let q_pos = order.iter().position(|c| c == "queue").unwrap();
    assert!(ref_pos < q_pos);

    prefs.move_column("referer", -1);
    let order_after = prefs.normalized_column_order();
    assert_eq!(
        order_after.iter().position(|c| c == "referer").unwrap(),
        ref_pos.saturating_sub(1)
    );

    // Width adjust clamps safely within [MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH]
    prefs.set_column_width("filename", 300);
    prefs.adjust_column_width("filename", 40);
    assert_eq!(prefs.column_width("filename"), 340);
    prefs.adjust_column_width("filename", 1000);
    assert_eq!(prefs.column_width("filename"), MAX_COLUMN_WIDTH);
    prefs.adjust_column_width("filename", -2000);
    assert_eq!(prefs.column_width("filename"), MIN_COLUMN_WIDTH);

    // Reset restores canonical defaults
    prefs.reset_table_columns();
    assert_eq!(prefs.column_order, default_column_order());
    assert_eq!(prefs.visible_columns, default_visible_columns());
    assert!(prefs.column_widths.is_empty());
}

#[test]
fn toolbar_supports_legacy_migration_toggle_reorder_and_reset() {
    let mut prefs = DesktopUiPrefs::default();
    prefs.toolbar_items = vec![
        "new_download".into(),
        "new_stream".into(),
        "batch_io".into(),
        "site_grabber".into(),
    ];
    let migrated = prefs.ordered_visible_toolbar_items();
    assert_eq!(
        migrated,
        vec!["add_url", "add_media", "batch_clipboard", "grabber"]
    );

    prefs.toggle_toolbar_item("clear_completed");
    assert!(prefs.is_toolbar_item_visible("clear_completed"));
    prefs.toggle_toolbar_item("add_media");
    assert!(!prefs.is_toolbar_item_visible("add_media"));

    prefs.reorder_toolbar_item("clear_completed", "add_url");
    assert_eq!(prefs.normalized_toolbar_order()[0], "clear_completed");
    assert_eq!(prefs.ordered_visible_toolbar_items()[0], "clear_completed");

    prefs.move_toolbar_item("clear_completed", 1);
    assert_eq!(prefs.normalized_toolbar_order()[1], "clear_completed");

    prefs.reset_toolbar();
    assert_eq!(prefs.toolbar_order, default_toolbar_order());
    assert_eq!(prefs.toolbar_items, default_toolbar_items());
}
