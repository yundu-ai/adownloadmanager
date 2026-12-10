use super::builtin::BUILTIN_LOCALES;
use super::loader::LocaleStore;
use super::schema::MODULE_NAMES;
use super::{translate_category, translate_status};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_locales_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "adm_i18n_test_{tag}_{}_{}",
        std::process::id(),
        nanos
    ));
    fs::create_dir_all(&dir).expect("create temp locales dir");
    dir
}

#[test]
fn builtin_locales_strictly_match_schema_and_share_identical_keys() {
    let store = LocaleStore::load(None);
    let locales = store.available_locales();
    assert_eq!(locales.len(), BUILTIN_LOCALES.len());
    assert_eq!(locales[0].code, "zh-CN");
    assert_eq!(locales[0].display_name, "简体中文");
    assert!(!locales[0].is_external);
    assert_eq!(locales[1].code, "en");
    assert_eq!(locales[1].display_name, "English");
    assert!(!locales[1].is_external);

    // Every built-in locale must embed all declared modules and share identical key sets.
    let expected_modules: BTreeSet<&str> = MODULE_NAMES.iter().copied().collect();
    let mut reference_keys: Option<Vec<(String, BTreeSet<String>)>> = None;

    for pack in BUILTIN_LOCALES {
        let actual_modules: BTreeSet<&str> = pack.modules.iter().map(|(m, _)| *m).collect();
        assert_eq!(
            actual_modules, expected_modules,
            "module mismatch for builtin locale {}",
            pack.code
        );

        let mut per_mod_keys = Vec::new();
        for &(module, raw) in pack.modules {
            let val: serde_json::Value = serde_json::from_str(raw)
                .unwrap_or_else(|e| panic!("invalid JSON {}/{module}.json: {e}", pack.code));
            let obj = val.as_object().expect("module json must be object");
            let keys: BTreeSet<String> = obj.keys().cloned().collect();
            for (k, v) in obj {
                assert!(
                    v.as_str().is_some_and(|s| !s.is_empty()),
                    "empty or non-string value at {}/{module}.json -> {k}",
                    pack.code
                );
            }
            per_mod_keys.push((module.to_string(), keys));
        }

        if let Some(ref ref_keys) = reference_keys {
            assert_eq!(
                &per_mod_keys, ref_keys,
                "key sets differ between builtin locales (checking {})",
                pack.code
            );
        } else {
            reference_keys = Some(per_mod_keys);
        }
    }
}

#[test]
fn loads_external_custom_language_pack_with_partial_modules_and_fallback() {
    let root = temp_locales_dir("custom_ja");
    let ja_dir = root.join("ja");
    fs::create_dir_all(&ja_dir).unwrap();
    fs::write(
        ja_dir.join("meta.json"),
        r#"{ "name": "日本語", "fallback": "en" }"#,
    )
    .unwrap();
    fs::write(
        ja_dir.join("toolbar.json"),
        r#"{ "btn_new_task": "新規タスク", "btn_options": "設定" }"#,
    )
    .unwrap();

    let store = LocaleStore::load(Some(&root));
    let list = store.available_locales();
    assert!(list
        .iter()
        .any(|l| l.code == "ja" && l.display_name == "日本語" && l.is_external));

    let ja = &store.resolve_entry("ja-JP").strings;
    assert_eq!(ja.toolbar.btn_new_task, "新規タスク");
    assert_eq!(ja.toolbar.btn_options, "設定");
    // Unspecified key falls back to English.
    assert_eq!(ja.toolbar.btn_resume, "Resume");
    // Unspecified module falls back to English.
    assert_eq!(ja.options.title, "ADM Options");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn external_pack_overrides_builtin_module_keys_and_ignores_malformed_json() {
    let root = temp_locales_dir("override_zh");
    // Underscore variant zh_CN should map onto built-in zh-CN instead of duplicating entries.
    let zh_dir = root.join("zh_CN");
    fs::create_dir_all(&zh_dir).unwrap();
    fs::write(
        zh_dir.join("toolbar.json"),
        r#"{ "btn_new_task": "自定义新建", "unknown_key": "ignored", "btn_resume": 12345 }"#,
    )
    .unwrap();
    // Broken JSON in another module should be ignored gracefully.
    fs::write(zh_dir.join("options.json"), "{ invalid json").unwrap();

    // Unrelated directory without locale files should be ignored.
    fs::create_dir_all(root.join("unrelated")).unwrap();

    let store = LocaleStore::load(Some(&root));
    let list = store.available_locales();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].code, "zh-CN");
    assert!(list[0].is_external);

    let zh = &store.resolve_entry("zh-CN").strings;
    assert_eq!(zh.toolbar.btn_new_task, "自定义新建");
    assert_eq!(zh.toolbar.btn_resume, "继续");
    assert_eq!(zh.options.title, "配置 ADM 选项");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn zh_variant_external_pack_defaults_fallback_to_zh_cn() {
    let root = temp_locales_dir("zh_tw");
    let tw_dir = root.join("zh-TW");
    fs::create_dir_all(&tw_dir).unwrap();
    fs::write(tw_dir.join("meta.json"), r#"{ "name": "繁體中文" }"#).unwrap();
    fs::write(tw_dir.join("toolbar.json"), r#"{ "btn_new_task": "新增任務" }"#).unwrap();

    let store = LocaleStore::load(Some(&root));
    let tw = &store.resolve_entry("zh_tw").strings;
    assert_eq!(tw.toolbar.btn_new_task, "新增任務");
    // Unspecified keys inherit zh-CN because zh-TW defaults fallback to zh-CN.
    assert_eq!(tw.toolbar.btn_options, "选项");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn resolves_codes_and_translates_categories_and_statuses() {
    let store = LocaleStore::load(None);
    assert_eq!(store.resolve_entry("en-US").info.code, "en");
    assert_eq!(store.resolve_entry("zh").info.code, "zh-CN");
    assert_eq!(store.resolve_entry("unknown-xx").info.code, "zh-CN");

    assert_eq!(translate_category("zh-CN", "Video"), "视频");
    assert_eq!(translate_category("en", "Video"), "Video");
    assert_eq!(translate_category("zh-CN", "CustomCat"), "CustomCat");

    assert_eq!(translate_status("zh-CN", "queued"), "排队中");
    assert_eq!(translate_status("en", "queued"), "Queued");
    assert_eq!(
        translate_status("zh-CN", "downloading (3/10)"),
        "分片下载中 (3/10)"
    );
    assert_eq!(translate_status("zh-CN", "failed: timeout"), "失败: timeout");
}
