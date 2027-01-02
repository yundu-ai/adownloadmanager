use std::path::PathBuf;
use std::sync::OnceLock;

use adm_ipc::{
    PluginCapability, PluginPermissionsDto, PluginRuntimeKind, PluginSourceKind, PluginStatus,
};
use adm_plugin::discovery::{EntryPayload, LoadedPluginPackage};
use adm_plugin::host::PluginHostBridge;
use adm_plugin::manifest::{PluginManifest, host_pattern_specificity, matches_host_pattern};
use adm_plugin::permissions::PermissionGuard;
use adm_plugin::pipeline::{ResolvedPluginRecord, rank_candidates};
use adm_plugin::runtime::HookKind;
use adm_plugin::runtime::js::invoke_js_hook;
use adm_plugin::runtime::ts::transpile_typescript;
use proptest::prelude::*;
use serde_json::{Value, json};

// ---------------------------------------------------------------------------
// P-26: rank_candidates
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct CandidateSpec {
    id_suffix: u16,
    status_idx: u8,
    enabled: bool,
    runtime_idx: u8,
    source_idx: u8,
    priority: i32,
    has_cap: bool,
    pattern_idx: u8,
}

fn candidate_spec_strategy() -> impl Strategy<Value = CandidateSpec> {
    (
        0u16..500,
        0u8..4,
        any::<bool>(),
        0u8..3,
        0u8..3,
        -100i32..=100,
        any::<bool>(),
        0u8..5,
    )
        .prop_map(
            |(id_suffix, status_idx, enabled, runtime_idx, source_idx, priority, has_cap, pattern_idx)| {
                CandidateSpec {
                    id_suffix,
                    status_idx,
                    enabled,
                    runtime_idx,
                    source_idx,
                    priority,
                    has_cap,
                    pattern_idx,
                }
            },
        )
}

fn build_record(idx: usize, spec: &CandidateSpec, target_cap: PluginCapability) -> ResolvedPluginRecord {
    let id = format!("test.p{:04}_{idx}", spec.id_suffix);
    let status = match spec.status_idx {
        0 => PluginStatus::Active,
        1 => PluginStatus::Disabled,
        2 => PluginStatus::PendingApproval,
        _ => PluginStatus::Invalid,
    };
    let runtime = match spec.runtime_idx {
        0 => PluginRuntimeKind::Js,
        1 => PluginRuntimeKind::Wasm,
        _ => PluginRuntimeKind::Declarative,
    };
    let source = match spec.source_idx {
        0 => PluginSourceKind::Builtin,
        1 => PluginSourceKind::User,
        _ => PluginSourceKind::UserOverride,
    };
    let host_patterns = match spec.pattern_idx {
        0 => vec!["www.douyin.com".to_string()],
        1 => vec!["*.douyin.com".to_string()],
        2 => vec!["*".to_string()],
        3 => Vec::new(),
        _ => vec!["unrelated.example".to_string()],
    };
    let capabilities = if spec.has_cap {
        vec![target_cap]
    } else {
        vec![PluginCapability::DownloadHooks]
    };
    let manifest = PluginManifest {
        schema_version: 1,
        id: id.clone(),
        name: id.clone(),
        version: "1.0.0".to_string(),
        description: String::new(),
        author: String::new(),
        homepage: None,
        runtime,
        entry: None,
        priority: spec.priority,
        host_patterns,
        capabilities,
        permissions: PluginPermissionsDto::default(),
        capture: None,
        settings_schema: None,
        license: None,
        engines: None,
        wit_version: None,
        provides: Vec::new(),
        dependencies: Default::default(),
        optional_dependencies: Default::default(),
        requires_tools: Vec::new(),
        sidecar: None,
        integrity: None,
    };
    ResolvedPluginRecord {
        package: LoadedPluginPackage {
            id,
            source,
            root_dir: None,
            manifest: Some(manifest),
            entry_payload: EntryPayload::None,
            load_error: None,
        },
        status,
        enabled: spec.enabled,
        needs_approval: false,
        approved_permissions: None,
        effective_settings: Value::Object(serde_json::Map::new()),
        last_diagnostic: None,
    }
}

fn rank_key(rec: &ResolvedPluginRecord, host: &str) -> (i8, i32, i8, i8, String) {
    let m = rec.package.manifest.as_ref().unwrap();
    let patterns = m.effective_host_patterns();
    let spec = if patterns.is_empty() {
        1
    } else {
        host_pattern_specificity(host, &patterns)
    };
    let is_override = i8::from(rec.package.source == PluginSourceKind::UserOverride);
    let is_user = i8::from(rec.package.source != PluginSourceKind::Builtin);
    (
        -is_override,
        -m.priority,
        -(spec as i8),
        -is_user,
        rec.package.id.clone(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p26_rank_candidates_filtering_order_and_permutation_invariance(
        specs in prop::collection::vec(candidate_spec_strategy(), 1..=20),
        perm_seed in any::<u64>(),
    ) {
        let host = "www.douyin.com";
        let cap = PluginCapability::Capture;
        let records: Vec<ResolvedPluginRecord> = specs
            .iter()
            .enumerate()
            .map(|(i, s)| build_record(i, s, cap))
            .collect();

        let ranked = rank_candidates(&records, host, cap);

        // 1. Every output record satisfies eligibility predicates.
        for rec in &ranked {
            let m = rec.package.manifest.as_ref().unwrap();
            prop_assert_eq!(rec.status, PluginStatus::Active);
            prop_assert!(rec.enabled);
            prop_assert_ne!(m.runtime, PluginRuntimeKind::Declarative);
            prop_assert!(m.has_capability(cap));
            let patterns = m.effective_host_patterns();
            let spec = if patterns.is_empty() {
                1
            } else {
                host_pattern_specificity(host, &patterns)
            };
            prop_assert!(spec > 0);
        }

        // 2. Output count equals exact count of eligible records.
        let expected_count = records
            .iter()
            .filter(|rec| {
                if rec.status != PluginStatus::Active || !rec.enabled {
                    return false;
                }
                let Some(m) = rec.package.manifest.as_ref() else {
                    return false;
                };
                if m.runtime == PluginRuntimeKind::Declarative || !m.has_capability(cap) {
                    return false;
                }
                let patterns = m.effective_host_patterns();
                let spec = if patterns.is_empty() {
                    1
                } else {
                    host_pattern_specificity(host, &patterns)
                };
                spec > 0
            })
            .count();
        prop_assert_eq!(ranked.len(), expected_count);

        // 3. Strictly sorted by (-is_user_override, -priority, -specificity, -is_user, id).
        for pair in ranked.windows(2) {
            prop_assert!(rank_key(pair[0], host) < rank_key(pair[1], host));
        }

        // 4. Permutation invariance under deterministic Fisher-Yates shuffle.
        let mut shuffled = records.clone();
        let mut state = perm_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        for i in (1..shuffled.len()).rev() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let j = (state as usize) % (i + 1);
            shuffled.swap(i, j);
        }
        let ranked_ids: Vec<&str> = ranked.iter().map(|r| r.package.id.as_str()).collect();
        let shuffled_ranked = rank_candidates(&shuffled, host, cap);
        let shuffled_ids: Vec<&str> = shuffled_ranked.iter().map(|r| r.package.id.as_str()).collect();
        prop_assert_eq!(ranked_ids, shuffled_ids);
    }
}

// ---------------------------------------------------------------------------
// P-27: Wasm deadline ticks & matches_host_pattern "*." rejection
// ---------------------------------------------------------------------------

#[cfg(feature = "wasm-runtime")]
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p27_wasm_deadline_ticks_monotonic_and_at_least_two(
        t1 in 0u64..10_000_000,
        t2 in 0u64..10_000_000,
    ) {
        use adm_plugin::runtime::wasm::wasm_deadline_ticks;
        let (lo, hi) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
        let ticks_lo = wasm_deadline_ticks(lo);
        let ticks_hi = wasm_deadline_ticks(hi);
        prop_assert!(ticks_lo >= 2);
        prop_assert!(ticks_hi >= 2);
        prop_assert_eq!(ticks_lo, lo.div_ceil(50).max(2));
        prop_assert_eq!(ticks_hi, hi.div_ceil(50).max(2));
        prop_assert!(ticks_lo <= ticks_hi);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn p27_matches_host_pattern_rejects_empty_wildcard_suffix(
        host in ".*",
        label in "[a-z0-9]{1,10}",
        tld in "[a-z]{2,6}",
        sub in "[a-z0-9]{1,8}",
    ) {
        prop_assert!(!matches_host_pattern(&host, "*."));
        prop_assert!(!matches_host_pattern(&host, " *. "));

        let domain = format!("{label}.{tld}");
        let wildcard = format!("*.{domain}");
        let subdomain = format!("{sub}.{domain}");
        let lookalike = format!("x{domain}");
        prop_assert!(matches_host_pattern(&domain, &wildcard));
        prop_assert!(matches_host_pattern(&subdomain, &wildcard));
        prop_assert!(!matches_host_pattern(&lookalike, &wildcard));
    }
}

// ---------------------------------------------------------------------------
// P-28: Douyin built-in plugin via Oxc + Boa JS runtime
// ---------------------------------------------------------------------------

fn douyin_transpiled_js() -> &'static str {
    static JS: OnceLock<String> = OnceLock::new();
    JS.get_or_init(|| {
        let src = include_str!("../../../../plugins/builtin/douyin/plugin.ts");
        transpile_typescript("plugin.ts", src).expect("douyin plugin.ts must transpile cleanly")
    })
}

fn make_douyin_bridge(settings: Value) -> PluginHostBridge {
    PluginHostBridge::new(
        settings,
        PermissionGuard {
            plugin_id: "builtin.douyin".to_string(),
            granted: PluginPermissionsDto::default(),
            data_root: PathBuf::from("/tmp/adm-prop-test"),
            plugin_data_dir: PathBuf::from("/tmp/adm-prop-test/plugin_data/builtin.douyin"),
            allowed_artifact_dirs: Vec::new(),
        },
        None,
    )
}

fn has_illegal_filename_char(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn p28_douyin_empty_fields_never_fallback_to_page_title(
        page_title in "[\\p{L}0-9 _-]{1,40}",
        append_video_id in any::<bool>(),
        max_len in 24u32..=200,
    ) {
        let settings = json!({
            "append_video_id": append_video_id,
            "max_filename_length": max_len,
        });
        let req = json!({
            "page_url": "https://www.douyin.com/discover",
            "page_title": page_title,
            "fields": {
                "author": "   ",
                "description": "",
                "video_id": ""
            },
            "media": [{ "url": "https://v.douyin.com/stream.mp4", "mime": "video/mp4" }]
        });
        let res = invoke_js_hook(
            douyin_transpiled_js(),
            HookKind::CaptureEnrich,
            &req,
            make_douyin_bridge(settings),
            2_000,
        )
        .expect("douyin hook must not error");
        prop_assert!(res.is_none(), "must return null when author/description/video_id are empty");
    }

    #[test]
    fn p28_douyin_naming_truncation_sanitization_and_video_id_preservation(
        author_core in "[a-zA-Z0-9\u{4e00}-\u{9fa5}]{1,20}",
        desc_core in "[a-zA-Z0-9\u{4e00}-\u{9fa5} ]{1,60}",
        add_illegal in any::<bool>(),
        add_hashtag in any::<bool>(),
        trailing_toggle in prop_oneof![Just(""), Just("...展开"), Just("…收起"), Just(" 展开")],
        video_id in "[0-9]{8,19}",
        page_title in "[a-zA-Z0-9 ]{1,30}",
        max_len in 24u32..=120,
        append_video_id in any::<bool>(),
        strip_hashtags in any::<bool>(),
    ) {
        let author = if add_illegal {
            format!("@{author_core}:/\\?*<>|")
        } else {
            format!("@{author_core}")
        };
        let mut desc = desc_core;
        if add_illegal {
            desc.push_str(" :\"<>|?*\\/");
        }
        if add_hashtag {
            desc.push_str(" #热门 #douyin");
        }
        desc.push_str(trailing_toggle);

        let settings = json!({
            "append_video_id": append_video_id,
            "strip_hashtags": strip_hashtags,
            "max_filename_length": max_len,
        });
        let req = json!({
            "page_url": "https://www.douyin.com/discover",
            "page_title": page_title,
            "fields": {
                "author": author,
                "description": desc,
                "video_id": video_id,
            },
            "media": [{ "url": "https://v.douyin.com/play.mp4", "mime": "video/mp4" }]
        });
        let res = invoke_js_hook(
            douyin_transpiled_js(),
            HookKind::CaptureEnrich,
            &req,
            make_douyin_bridge(settings),
            2_000,
        )
        .expect("douyin hook must not error")
        .expect("non-empty fields must produce response");

        let filename = res["filename"].as_str().expect("filename string");
        prop_assert!(!has_illegal_filename_char(filename), "illegal char in: {filename:?}");
        prop_assert!(filename.ends_with(".mp4"), "expected .mp4 suffix: {filename:?}");
        let stem = filename.strip_suffix(".mp4").unwrap();
        prop_assert!(!stem.ends_with(".mp4"), "double container suffix in: {filename:?}");
        prop_assert!(!stem.ends_with(".webm") && !stem.ends_with(".mkv"), "double suffix: {filename:?}");
        prop_assert!(
            !stem.ends_with("展开") && !stem.ends_with("收起"),
            "trailing toggle leaked into stem: {stem:?}"
        );

        if append_video_id {
            // plugin.ts skips the `[id]` suffix when the stem already embeds the id
            // (author-only fallback `author - id`), so accept the bare id as well.
            let tag = format!("[{video_id}]");
            prop_assert!(
                stem.contains(&tag) || stem.contains(&video_id),
                "video_id {video_id} did not survive truncation (max_len={max_len}) in {stem:?}"
            );
        }
    }
}
