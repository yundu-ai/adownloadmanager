use adm_core::ftp::write_ftp_line;
use adm_core::probe::{infer_filename, sanitize_filename};
use adm_core::{
    eval_pac_directive, is_host_bypassed, numbered_candidate, redact_proxy_url,
    select_best_host_match, DynamicSegmentScheduler, HttpAuth,
};
use proptest::prelude::*;
use reqwest::header::HeaderMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

fn secret_strategy() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_~-]{12,28}".prop_map(|s| format!("sec_{s}_end"))
}

fn label_strategy() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9]{0,7}"
}

fn domain_strategy() -> impl Strategy<Value = String> {
    (label_strategy(), "[a-z]{2,5}").prop_map(|(a, b)| format!("{a}.{b}"))
}

fn toggle_case(s: &str, mask: u64) -> String {
    s.chars()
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

#[derive(Debug, Clone)]
enum SchedOp {
    Claim { worker: usize },
    Reserve { seg_idx: usize, len: usize },
    Confirm { seg_idx: usize, len: usize },
    Cancel { seg_idx: usize },
    Commit { seg_idx: usize, len: usize },
    Release { seg_idx: usize },
}

fn sched_op_strategy() -> impl Strategy<Value = SchedOp> {
    prop_oneof![
        (1usize..=8).prop_map(|worker| SchedOp::Claim { worker }),
        (0usize..16, 0usize..=2048).prop_map(|(seg_idx, len)| SchedOp::Reserve { seg_idx, len }),
        (0usize..16, 0usize..=2048).prop_map(|(seg_idx, len)| SchedOp::Confirm { seg_idx, len }),
        (0usize..16).prop_map(|seg_idx| SchedOp::Cancel { seg_idx }),
        (0usize..16, 0usize..=2048).prop_map(|(seg_idx, len)| SchedOp::Commit { seg_idx, len }),
        (0usize..16).prop_map(|seg_idx| SchedOp::Release { seg_idx }),
    ]
}

fn assert_scheduler_partition(sched: &DynamicSegmentScheduler, total_size: u64) -> Result<(), TestCaseError> {
    let snap = sched.snapshot();
    prop_assert_eq!(snap.total_size, total_size);
    if total_size == 0 {
        prop_assert!(snap.segments.is_empty());
        prop_assert_eq!(snap.downloaded_bytes, 0);
        return Ok(());
    }
    let mut segs = snap.segments;
    segs.sort_by_key(|s| s.start);
    prop_assert_eq!(segs[0].start, 0);
    let mut sum_downloaded = 0u64;
    for (idx, seg) in segs.iter().enumerate() {
        prop_assert!(seg.start <= seg.current && seg.current <= seg.end);
        prop_assert!(seg.start < seg.end);
        sum_downloaded += seg.current - seg.start;
        if idx + 1 < segs.len() {
            prop_assert_eq!(seg.end, segs[idx + 1].start);
        }
    }
    prop_assert_eq!(segs.last().unwrap().end, total_size);
    prop_assert_eq!(snap.downloaded_bytes, sum_downloaded);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // P-02: redact_proxy_url & HttpAuth Debug never leak secrets; redaction is idempotent and preserves host/port.
    #[test]
    fn p02_redact_proxy_url_and_http_auth_debug(
        scheme in prop_oneof![Just("http"), Just("https"), Just("socks5h")],
        host in domain_strategy(),
        port in 1u16..=65535u16,
        user in secret_strategy(),
        pass in secret_strategy(),
    ) {
        let raw = format!("{scheme}://{user}:{pass}@{host}:{port}/");
        let once = redact_proxy_url(&raw);
        let twice = redact_proxy_url(&once);

        prop_assert_eq!(&once, &twice);
        prop_assert!(!once.contains(&user));
        prop_assert!(!once.contains(&pass));

        let parsed = Url::parse(&once).expect("redacted URL remains parseable");
        prop_assert_eq!(parsed.host_str(), Some(host.as_str()));
        prop_assert_eq!(parsed.port_or_known_default(), Some(port));

        let auth = HttpAuth::new(user, pass.clone()).with_domain("CORP");
        let dbg = format!("{auth:?}");
        prop_assert!(!dbg.contains(&pass));
    }

    // P-05: write_ftp_line succeeds iff no CR/LF; writes 0 bytes on Err and exact `cmd + "\r\n"` on Ok.
    #[test]
    fn p05_write_ftp_line_framing_and_crlf_rejection(
        cmd in "[\x00-\x7f]{0,64}",
    ) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let mut buf: Vec<u8> = Vec::new();
        let res = rt.block_on(write_ftp_line(&mut buf, &cmd, Duration::from_secs(1)));

        let has_crlf = cmd.contains('\r') || cmd.contains('\n');
        if has_crlf {
            prop_assert!(res.is_err());
            prop_assert!(buf.is_empty());
        } else {
            prop_assert!(res.is_ok());
            prop_assert_eq!(buf, format!("{cmd}\r\n").into_bytes());
        }
    }

    // P-06: sanitize_filename never yields `.`/`..`, path separators, or control chars, and is idempotent.
    #[test]
    fn p06_sanitize_filename_invariants(raw in ".{0,80}") {
        let clean = sanitize_filename(&raw);
        prop_assert_ne!(clean.as_str(), ".");
        prop_assert_ne!(clean.as_str(), "..");
        prop_assert!(!clean.contains('/'));
        prop_assert!(!clean.contains('\\'));
        prop_assert!(!clean.chars().any(|c| c.is_control()));
        prop_assert_eq!(sanitize_filename(&clean), clean);
    }

    #[test]
    fn p06_sanitize_filename_non_empty_for_alnum_leaf(
        prefix in "[a-zA-Z0-9_/\\\\]{0,16}",
        leaf in "[a-zA-Z0-9]{1,20}",
        ext in prop::option::of("[a-z0-9]{1,5}"),
    ) {
        let raw = match ext {
            Some(e) => format!("{prefix}/{leaf}.{e}"),
            None => format!("{prefix}/{leaf}"),
        };
        let clean = sanitize_filename(&raw);
        prop_assert!(!clean.is_empty());

        let url = Url::parse(&format!("https://example.com/{leaf}")).unwrap();
        let inferred = infer_filename(&HeaderMap::new(), &url);
        prop_assert!(!inferred.is_empty());
    }

    // P-13: is_host_bypassed case/trailing-dot invariance, loopback always bypassed, and exact boundary semantics.
    #[test]
    fn p13_is_host_bypassed_invariants(
        sub in label_strategy(),
        dom in domain_strategy(),
        case_mask in any::<u64>(),
        dots in 0usize..=3,
        extra_rules in prop::collection::vec(domain_strategy(), 0..4),
    ) {
        // Loopback is always bypassed regardless of bypass_list.
        for lb in ["127.0.0.1", "localhost", "LOCALHOST.", "::1", "[::1]"] {
            prop_assert!(is_host_bypassed(lb, &extra_rules));
        }

        let sub_host = format!("{sub}.{dom}");
        let evil_host = format!("evil{dom}");
        let trailing = ".".repeat(dots);

        // `*.d` matches `sub.d`, rejects bare `d` and `evil<d>`.
        let star_list = vec![format!("*.{dom}")];
        let sub_variant = format!("{}{trailing}", toggle_case(&sub_host, case_mask));
        let dom_variant = format!("{}{trailing}", toggle_case(&dom, case_mask));
        let evil_variant = format!("{}{trailing}", toggle_case(&evil_host, case_mask));

        prop_assert_eq!(is_host_bypassed(&sub_host, &star_list), is_host_bypassed(&sub_variant, &star_list));
        prop_assert_eq!(is_host_bypassed(&dom, &star_list), is_host_bypassed(&dom_variant, &star_list));
        prop_assert_eq!(is_host_bypassed(&evil_host, &star_list), is_host_bypassed(&evil_variant, &star_list));

        prop_assert!(is_host_bypassed(&sub_variant, &star_list));
        prop_assert!(!is_host_bypassed(&dom_variant, &star_list));
        prop_assert!(!is_host_bypassed(&evil_variant, &star_list));

        // `.d` matches both `sub.d` and bare `d`, rejects `evil<d>`.
        let dot_list = vec![format!(".{dom}")];
        prop_assert!(is_host_bypassed(&sub_variant, &dot_list));
        prop_assert!(is_host_bypassed(&dom_variant, &dot_list));
        prop_assert!(!is_host_bypassed(&evil_variant, &dot_list));
    }

    // P-14: select_best_host_match strict precedence, permutation invariance, and non-matching monotonicity.
    #[test]
    fn p14_select_best_host_match_precedence_permutation_monotonicity(
        l1 in label_strategy(),
        l2 in label_strategy(),
        l3 in label_strategy(),
        tld in "[a-z]{2,5}",
        other_dom in domain_strategy(),
        perm_seed in any::<usize>(),
    ) {
        let base = format!("{l3}.{tld}");
        let mid = format!("{l2}.{base}");
        let exact = format!("{l1}.{mid}");
        let url = format!("https://{exact}/file.bin");

        let p_star = "*".to_string();
        let p_short = format!("*.{base}");
        let p_long = format!("*.{mid}");
        let p_exact = exact.clone();

        // Exact > longest wildcard > shorter wildcard > `*`.
        let mut all = vec![p_star.clone(), p_short.clone(), p_long.clone(), p_exact.clone()];
        let rot = perm_seed % all.len();
        all.rotate_left(rot);
        let winner = select_best_host_match(&url, &all, |s| s.as_str()).unwrap();
        prop_assert_eq!(winner, &p_exact);

        // Without exact, longest wildcard wins regardless of order.
        let mut wild_only = vec![p_star.clone(), p_short.clone(), p_long.clone()];
        let wild_rot = perm_seed % wild_only.len();
        wild_only.rotate_left(wild_rot);
        let wild_winner = select_best_host_match(&url, &wild_only, |s| s.as_str()).unwrap();
        prop_assert_eq!(wild_winner, &p_long);

        // Adding a non-matching rule preserves the winner.
        let non_matching = format!("unrelated-{other_dom}");
        prop_assume!(!exact.ends_with(&non_matching));
        let mut extended = wild_only.clone();
        extended.push(non_matching);
        let ext_winner = select_best_host_match(&url, &extended, |s| s.as_str()).unwrap();
        prop_assert_eq!(ext_winner, wild_winner);
    }

    // P-31: numbered_candidate is strictly injective for n >= 1 and preserves parent & extension.
    #[test]
    fn p31_numbered_candidate_injective_and_preserves_parts(
        dir in "[a-z0-9]{1,8}/[a-z0-9]{1,8}",
        stem in "[a-zA-Z0-9_-]{1,16}",
        ext in "[a-z0-9]{1,6}",
        n1 in 1u32..=100_000,
        n2 in 1u32..=100_000,
    ) {
        prop_assume!(n1 != n2);
        let base = PathBuf::from(&dir).join(format!("{stem}.{ext}"));
        let c1 = numbered_candidate(&base, n1);
        let c2 = numbered_candidate(&base, n2);

        prop_assert_ne!(&c1, &c2);
        prop_assert_eq!(c1.parent(), Some(Path::new(&dir)));
        prop_assert_eq!(c2.parent(), Some(Path::new(&dir)));
        prop_assert_eq!(c1.extension().and_then(|e| e.to_str()), Some(ext.as_str()));
        prop_assert_eq!(c2.extension().and_then(|e| e.to_str()), Some(ext.as_str()));
    }

    // Bonus: stateful DynamicSegmentScheduler preserves exact [0, total_size) partition across random op sequences.
    #[test]
    fn bonus_scheduler_preserves_exact_partition(
        total_size in 0u64..=65_536,
        min_split in 2u64..=1024,
        ops in prop::collection::vec(sched_op_strategy(), 1..64),
    ) {
        let sched = DynamicSegmentScheduler::new(total_size, min_split);
        assert_scheduler_partition(&sched, total_size)?;

        for op in ops {
            let ids: Vec<u64> = sched.snapshot().segments.iter().map(|s| s.id).collect();
            match op {
                SchedOp::Claim { worker } => {
                    let _ = sched.claim_or_steal_for_worker(Some(worker));
                }
                SchedOp::Reserve { seg_idx, len } if !ids.is_empty() => {
                    let id = ids[seg_idx % ids.len()];
                    let _ = sched.reserve_chunk(id, len);
                }
                SchedOp::Confirm { seg_idx, len } if !ids.is_empty() => {
                    let id = ids[seg_idx % ids.len()];
                    let _ = sched.confirm_chunk(id, len);
                }
                SchedOp::Cancel { seg_idx } if !ids.is_empty() => {
                    let id = ids[seg_idx % ids.len()];
                    sched.cancel_reservation(id);
                }
                SchedOp::Commit { seg_idx, len } if !ids.is_empty() => {
                    let id = ids[seg_idx % ids.len()];
                    let _ = sched.commit_chunk(id, len);
                }
                SchedOp::Release { seg_idx } if !ids.is_empty() => {
                    let id = ids[seg_idx % ids.len()];
                    sched.release_on_error(id);
                }
                _ => {}
            }
            assert_scheduler_partition(&sched, total_size)?;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20))]

    // P-15: eval_pac_directive handles arbitrary UTF-8 comments, string concatenation equivalence, and terminates on errors/loops.
    #[test]
    fn p15_eval_pac_comments_and_concat_equivalence(
        comment in "[^\\r\\n]{0,40}",
        host in domain_strategy(),
        port in 1024u16..=65535u16,
    ) {
        let literal_script = format!(
            "// {comment}\nfunction FindProxyForURL(url, host) {{ return \"PROXY {host}:{port}\"; }}"
        );
        let concat_script = format!(
            "function FindProxyForURL(url, host) {{ var p = \"PROXY \"; return p + \"{host}\" + \":\" + \"{port}\"; }}"
        );
        let r1 = eval_pac_directive(&literal_script, "https://example.com/", "example.com");
        let r2 = eval_pac_directive(&concat_script, "https://example.com/", "example.com");
        let expected = format!("PROXY {host}:{port}");
        prop_assert_eq!(r1.as_deref(), Some(expected.as_str()));
        prop_assert_eq!(r1, r2);
    }

    #[test]
    fn p15_eval_pac_terminates_on_syntax_errors_and_infinite_loops(
        garbage in ".{0,60}",
        infinite in any::<bool>(),
    ) {
        let script = if infinite {
            "function FindProxyForURL(url, host) { while (true) {} return 'DIRECT'; }".to_string()
        } else {
            format!("function FindProxyForURL( {{{garbage}")
        };
        let res = eval_pac_directive(&script, "https://example.com/", "example.com");
        prop_assert!(res.is_none());
    }
}
