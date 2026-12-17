//! Property-based tests for pure helper invariants in `adm-daemon`
//! (P-06, P-07, P-08, P-10, P-12, P-16, P-29, P-35).

use std::path::{Component, Path};

use adm_core::auth::crypto::base64_encode;
use adm_ipc::{
    normalize_url_for_dedup, GrabberDomainScope, GrabberProjectConfigDto, GrabberTemplateDto,
};
use proptest::prelude::*;
use url::Url;

use super::grabber::probe::should_attach_cookie;
use super::grabber::templates::sanitize_grabber_template;
use super::offers::title::{
    ensure_mp4_extension, has_explicit_media_container_ext, sanitize_filename,
    sanitize_task_filename,
};
use super::plugins::{sanitize_subdirectory, strip_internal_adm_headers};
use super::publish::redact_cli_output;
use super::tasks::batch_ops::parse_basic_auth_header;

const RESERVED_ADM_HEADERS: &[&str] = &[
    "x-adm-save-dir",
    "x-adm-category",
    "x-adm-subdirectory",
    "x-adm-metadata",
    "x-adm-publish-draft-on-complete",
];

const MEDIA_CONTAINER_EXTS: &[&str] = &[
    ".mp4", ".m4v", ".m4a", ".mkv", ".webm", ".flv", ".mov", ".avi", ".ogv", ".wmv", ".3gp",
    ".ts", ".m2ts", ".mp3", ".ogg", ".opus", ".aac", ".flac", ".wav",
];

fn mix_ascii_case(input: &str, mask: u64) -> String {
    input
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if ((mask >> (i % 64)) & 1) == 1 {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

fn arb_host() -> impl Strategy<Value = String> {
    ("[a-z]{2,8}", "[a-z]{2,5}").prop_map(|(name, tld)| format!("{name}.{tld}"))
}

fn arb_non_reserved_header_name() -> impl Strategy<Value = String> {
    "[A-Za-z][A-Za-z0-9-]{0,18}"
        .prop_filter("must not be reserved x-adm-* header", |k| {
            !RESERVED_ADM_HEADERS.contains(&k.to_ascii_lowercase().as_str())
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // P-06: sanitize_task_filename always yields a single safe normal path component and is idempotent.
    #[test]
    fn property_p06_sanitize_task_filename_safe_and_idempotent(raw in ".*") {
        let out = sanitize_task_filename(&raw);
        prop_assert!(!out.is_empty());
        prop_assert_ne!(out.as_str(), ".");
        prop_assert_ne!(out.as_str(), "..");

        let comps: Vec<Component<'_>> = Path::new(&out).components().collect();
        prop_assert_eq!(comps.len(), 1, "expected 1 component for {:?}", out);
        prop_assert!(matches!(comps[0], Component::Normal(_)));
        prop_assert_eq!(sanitize_task_filename(&out), out);
    }

    // P-06: sanitize_subdirectory produces only Normal components (no traversal/root/prefix) and is idempotent.
    #[test]
    fn property_p06_sanitize_subdirectory_normal_components_and_idempotent(
        raw in "[a-zA-Z0-9._/\\\\ :*?\"<>|-]{0,64}"
    ) {
        let sub = sanitize_subdirectory(&raw);
        for comp in sub.components() {
            prop_assert!(
                matches!(comp, Component::Normal(_)),
                "unexpected non-normal component {:?} in {:?}",
                comp,
                sub
            );
        }
        let roundtrip = sanitize_subdirectory(&sub.to_string_lossy());
        prop_assert_eq!(roundtrip, sub);
    }

    // P-07: should_attach_cookie enforces AllowExternalResources == SameHost and strict subdomain boundary.
    #[test]
    fn property_p07_should_attach_cookie_scope_and_spoof_resistance(
        host in arb_host(),
        sub in "[a-z]{1,6}",
        evil in "[a-z]{1,6}",
        path in "/[a-z0-9/_-]{0,16}",
    ) {
        let start = Url::parse(&format!("https://{host}/start")).unwrap();
        let same = Url::parse(&format!("https://{host}{path}")).unwrap();
        let child = Url::parse(&format!("https://{sub}.{host}{path}")).unwrap();
        let spoof = Url::parse(&format!("https://{evil}{host}{path}")).unwrap();
        let other = Url::parse(&format!("https://other-{evil}.invalid{path}")).unwrap();

        for target in [&same, &child, &spoof, &other] {
            prop_assert_eq!(
                should_attach_cookie(target, &start, GrabberDomainScope::AllowExternalResources),
                should_attach_cookie(target, &start, GrabberDomainScope::SameHost),
            );
        }

        prop_assert!(should_attach_cookie(&same, &start, GrabberDomainScope::SameHost));
        prop_assert!(should_attach_cookie(&same, &start, GrabberDomainScope::IncludeSubdomains));
        prop_assert!(!should_attach_cookie(&child, &start, GrabberDomainScope::SameHost));
        prop_assert!(should_attach_cookie(&child, &start, GrabberDomainScope::IncludeSubdomains));

        // Prefix-spoofed host `evil<host>` must never receive cookies under any scope.
        for scope in [
            GrabberDomainScope::SameHost,
            GrabberDomainScope::IncludeSubdomains,
            GrabberDomainScope::AllowExternalResources,
        ] {
            prop_assert!(!should_attach_cookie(&spoof, &start, scope));
            prop_assert!(!should_attach_cookie(&other, &start, scope));
        }
    }

    // P-07: sanitize_grabber_template always strips cookie_header to None and is idempotent.
    #[test]
    fn property_p07_sanitize_grabber_template_strips_cookie_and_is_idempotent(
        cookie in "[A-Za-z0-9_=; -]{1,48}",
        name in "[A-Za-z0-9 _-]{1,24}",
    ) {
        let mut cfg = GrabberProjectConfigDto::default();
        cfg.name = name.clone();
        cfg.cookie_header = Some(cookie);
        let tpl = GrabberTemplateDto {
            template_id: "tpl_prop".into(),
            name,
            is_builtin: false,
            config_json: serde_json::to_string(&cfg).unwrap(),
            updated_at: 0,
        };

        let once = sanitize_grabber_template(tpl);
        let parsed: GrabberProjectConfigDto = serde_json::from_str(&once.config_json).unwrap();
        prop_assert_eq!(parsed.cookie_header, None);

        let twice = sanitize_grabber_template(once.clone());
        prop_assert_eq!(twice.config_json, once.config_json);
    }

    // P-08: strip_internal_adm_headers removes all reserved X-ADM-* headers case-insensitively
    // while preserving all non-reserved headers verbatim, and is idempotent.
    #[test]
    fn property_p08_strip_internal_adm_headers_preserves_others_and_idempotent(
        keep in prop::collection::hash_map(arb_non_reserved_header_name(), "[A-Za-z0-9 _.:/-]{0,32}", 0..8),
        reserved_vals in prop::collection::vec((0usize..5, any::<u64>(), "[A-Za-z0-9 _/-]{0,24}"), 0..8),
    ) {
        let mut headers = keep.clone();
        for (idx, mask, val) in reserved_vals {
            headers.insert(mix_ascii_case(RESERVED_ADM_HEADERS[idx], mask), val);
        }

        strip_internal_adm_headers(&mut headers);
        for k in headers.keys() {
            prop_assert!(!RESERVED_ADM_HEADERS.contains(&k.to_ascii_lowercase().as_str()));
        }
        prop_assert_eq!(&headers, &keep);

        let snapshot = headers.clone();
        strip_internal_adm_headers(&mut headers);
        prop_assert_eq!(headers, snapshot);
    }

    // P-10: redact_cli_output strips secrets for known credential patterns, is idempotent,
    // and never panics on arbitrary UTF-8.
    #[test]
    fn property_p10_redact_cli_output_arbitrary_utf8_idempotent(raw in "\\PC{0,200}") {
        let once = redact_cli_output(&raw);
        let twice = redact_cli_output(&once);
        prop_assert_eq!(twice, once);
    }

    #[test]
    fn property_p10_redact_cli_output_strips_known_secret_patterns(
        secret in "[A-Za-z0-9_-]{10,24}",
        safe_line in "[a-z0-9 ._-]{1,32}".prop_filter("no secret key", |s| {
            !s.contains('=') && !s.contains(':') && !s.contains('"')
        }),
    ) {
        let patterns = [
            format!("SESSDATA={secret}"),
            format!("bili_jct={secret}"),
            format!("Authorization: Bearer {secret}"),
            format!("Cookie: sid={secret}"),
            format!("access_token={secret}"),
            format!("refresh_token={secret}"),
            format!("client_secret={secret}"),
            format!("ac_time_value={secret}"),
        ];
        let combined = format!("{safe_line}\n{}", patterns.join("\n"));
        let redacted = redact_cli_output(&combined);
        prop_assert!(!redacted.contains(&secret), "secret leaked in: {redacted}");
        let expected_prefix = format!("{safe_line}\n");
        prop_assert!(redacted.starts_with(&expected_prefix));
        prop_assert_eq!(redact_cli_output(&redacted), redacted);
    }

    // P-12: parse_basic_auth_header roundtrips arbitrary valid user (no ':') and UTF-8 pass.
    #[test]
    fn property_p12_parse_basic_auth_header_roundtrip(
        user in "[^:]{0,32}",
        pass in "\\PC{0,32}",
        lowercase_scheme in any::<bool>(),
    ) {
        let encoded = base64_encode(format!("{user}:{pass}").as_bytes());
        let prefix = if lowercase_scheme { "basic " } else { "Basic " };
        let header = format!("  {prefix}{encoded}  ");
        prop_assert_eq!(parse_basic_auth_header(&header), Some((user, pass)));
    }

    // P-16: Multi-byte UTF-8 truncation in sanitize_filename never panics and is a strict char prefix.
    #[test]
    fn property_p16_multibyte_utf8_truncation_never_panics_and_is_char_prefix(
        raw in "\\PC{0,260}",
        clean_units in prop::collection::vec(prop_oneof![Just('中'), Just('🦀'), Just('é'), Just('a')], 1..220),
    ) {
        let any_out = sanitize_filename(&raw);
        prop_assert!(any_out.chars().count() <= 160);

        let clean_input: String = clean_units.into_iter().collect();
        let clean_out = sanitize_filename(&clean_input);
        let expected_len = clean_input.chars().count().min(160);
        prop_assert_eq!(clean_out.chars().count(), expected_len);
        let expected_prefix: String = clean_input.chars().take(expected_len).collect();
        prop_assert_eq!(clean_out, expected_prefix);
    }

    // P-29: has_explicit_media_container_ext case-insensitivity and .admpart / non-media handling.
    #[test]
    fn property_p29_media_container_ext_and_non_media_handling(
        stem in "[A-Za-z0-9_-]{1,20}",
        ext_idx in 0usize..MEDIA_CONTAINER_EXTS.len(),
        case_mask in any::<u64>(),
        non_media_ext in prop_oneof![Just(".admpart"), Just(".bin"), Just(".zip"), Just(".txt"), Just(".json")],
    ) {
        let media_name = format!("{stem}{}", mix_ascii_case(MEDIA_CONTAINER_EXTS[ext_idx], case_mask));
        prop_assert!(has_explicit_media_container_ext(&media_name.to_ascii_lowercase()));
        prop_assert_eq!(ensure_mp4_extension(&media_name), media_name);

        let non_media_name = format!("{stem}{}", mix_ascii_case(non_media_ext, case_mask));
        prop_assert!(!has_explicit_media_container_ext(&non_media_name.to_ascii_lowercase()));
        prop_assert_eq!(ensure_mp4_extension(&non_media_name), format!("{non_media_name}.mp4"));

        // Double extension ending in .admpart must not be treated as a media container.
        let part_name = format!("{stem}{}.admpart", MEDIA_CONTAINER_EXTS[ext_idx]);
        prop_assert!(!has_explicit_media_container_ext(&part_name.to_ascii_lowercase()));
    }

    // P-35 (pure): normalize_url_for_dedup strips #fragment and is idempotent.
    #[test]
    fn property_p35_normalize_url_for_dedup_fragment_and_idempotent(
        host in arb_host(),
        path in "/[a-zA-Z0-9._/-]{0,24}",
        query in "[a-z0-9=&_-]{0,16}",
        frag in "[a-zA-Z0-9._-]{0,16}",
    ) {
        let base = if query.is_empty() {
            format!("https://{host}{path}")
        } else {
            format!("https://{host}{path}?{query}")
        };
        let with_frag = format!("{base}#{frag}");

        let norm_base = normalize_url_for_dedup(&base);
        let norm_frag = normalize_url_for_dedup(&with_frag);
        prop_assert_eq!(&norm_frag, &norm_base);
        prop_assert!(!norm_frag.contains('#'));
        prop_assert_eq!(normalize_url_for_dedup(&norm_frag), norm_frag);
    }
}
