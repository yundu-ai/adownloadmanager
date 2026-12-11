//! Per-domain host matching rules (connection limits and directory-scoped Site Logins).

use serde::{Deserialize, Serialize};
use url::Url;

/// Maps a host pattern (exact domain or `*.suffix`) to a per-host max connection override/limit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostConnectionRule {
    pub pattern: String,
    pub max_connections: usize,
}

impl HostConnectionRule {
    pub fn new(pattern: impl Into<String>, max_connections: usize) -> Self {
        Self {
            pattern: pattern.into(),
            max_connections: max_connections.max(1),
        }
    }
}

/// Extract a normalized lowercase host (without port or IPv6 brackets) from a URL or bare host string.
pub fn extract_host(url_or_host: &str) -> Option<String> {
    let trimmed = url_or_host.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        return parsed.host_str().map(normalize_host);
    }
    // Fallback for bare host[:port]
    let host_part = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or(trimmed)
    } else {
        trimmed.split(':').next().unwrap_or(trimmed)
    };
    let norm = normalize_host(host_part);
    (!norm.is_empty()).then_some(norm)
}

/// Extract the URL path component (always beginning with `/`), defaulting to `"/"` for bare hosts.
pub fn extract_url_path(url_or_host: &str) -> String {
    let trimmed = url_or_host.trim();
    if let Ok(parsed) = Url::parse(trimmed) {
        let p = parsed.path();
        return if p.is_empty() {
            "/".to_string()
        } else {
            p.to_string()
        };
    }
    "/".to_string()
}

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Normalize a `SiteLogin` directory `path_prefix`:
/// - Empty / whitespace -> `""` (matches entire host as lowest priority)
/// - `"/"` or `"///"` -> `"/"`
/// - `"private/docs/"` -> `"/private/docs"` (leading `/`, no trailing `/`)
pub fn normalize_path_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed.trim_end_matches('/');
    if stripped.is_empty() {
        return "/".to_string();
    }
    if stripped.starts_with('/') {
        stripped.to_string()
    } else {
        format!("/{stripped}")
    }
}

/// Segment-boundary-safe directory prefix match.
///
/// Returns `Some(specificity)` when `url_path` matches `prefix`:
/// - Empty `prefix` -> `Some(0)` (matches entire host with lowest priority)
/// - `"/"` -> `Some(1)` (matches any path starting with `/`)
/// - `"/private"` -> matches `"/private"` and `"/private/a.zip"` (`Some(8)`),
///   does NOT match `"/private2/a.zip"`.
pub fn matches_path_prefix(prefix: &str, url_path: &str) -> Option<usize> {
    let norm = normalize_path_prefix(prefix);
    if norm.is_empty() {
        return Some(0);
    }
    let path_clean = if url_path.starts_with('/') {
        url_path.to_string()
    } else {
        format!("/{url_path}")
    };
    if norm == "/" {
        return Some(1);
    }
    if path_clean == norm {
        return Some(norm.len());
    }
    if path_clean.starts_with(&norm) && path_clean.as_bytes().get(norm.len()) == Some(&b'/') {
        return Some(norm.len());
    }
    None
}

/// Returns true if `host` matches `pattern`.
///
/// Supported patterns (case-insensitive):
/// - Exact domain or IP: `example.com`, `127.0.0.1`
/// - Wildcard subdomain: `*.example.com` (matches `a.example.com`, `a.b.example.com`; does NOT match `notexample.com`)
/// - Global wildcard: `*`
pub fn matches_host_pattern(pattern: &str, host: &str) -> bool {
    let pat = normalize_host(pattern);
    let h = normalize_host(host);
    if pat.is_empty() || h.is_empty() {
        return false;
    }
    if pat == "*" {
        return true;
    }
    if let Some(suffix) = pat.strip_prefix("*.") {
        if suffix.is_empty() {
            return false;
        }
        return h.len() > suffix.len()
            && h.ends_with(suffix)
            && h.as_bytes()[h.len() - suffix.len() - 1] == b'.';
    }
    h == pat
}

fn host_pattern_rank(pat: &str) -> (u8, usize) {
    if pat == "*" {
        (0u8, 0usize)
    } else if let Some(suffix) = pat.strip_prefix("*.") {
        (1u8, suffix.len())
    } else {
        (2u8, pat.len())
    }
}

/// Select the most specific matching item for `url_or_host`:
/// exact match > longest wildcard suffix > `*`.
pub fn select_best_host_match<'a, T>(
    url_or_host: &str,
    items: &'a [T],
    pattern_of: impl Fn(&'a T) -> &'a str,
) -> Option<&'a T> {
    select_best_host_and_path_match(url_or_host, items, pattern_of, |_| "")
}

/// Select the most specific matching item by host specificity first
/// (exact > longest `*.suffix` > `*`), and within equal host specificity
/// by longest matching segment-safe `path_prefix` (empty prefix = lowest priority).
pub fn select_best_host_and_path_match<'a, T>(
    url_or_host: &str,
    items: &'a [T],
    host_pattern_of: impl Fn(&'a T) -> &'a str,
    path_prefix_of: impl Fn(&'a T) -> &'a str,
) -> Option<&'a T> {
    let host = extract_host(url_or_host)?;
    let url_path = extract_url_path(url_or_host);
    let mut best: Option<(u8, usize, usize, &'a T)> = None;

    for item in items {
        let pat = normalize_host(host_pattern_of(item));
        if !matches_host_pattern(&pat, &host) {
            continue;
        }
        let Some(path_spec) = matches_path_prefix(path_prefix_of(item), &url_path) else {
            continue;
        };
        let (rank, host_spec) = host_pattern_rank(&pat);
        let better = match best {
            None => true,
            Some((b_rank, b_host, b_path, _)) => (rank, host_spec, path_spec) > (b_rank, b_host, b_path),
        };
        if better {
            best = Some((rank, host_spec, path_spec, item));
        }
    }

    best.map(|(_, _, _, item)| item)
}

/// Select the most specific matching rule for `url_or_host`:
/// exact match > longest wildcard suffix > `*`.
pub fn match_host_rule<'a>(
    url_or_host: &str,
    rules: &'a [HostConnectionRule],
) -> Option<&'a HostConnectionRule> {
    select_best_host_match(url_or_host, rules, |r| r.pattern.as_str())
}

/// Resolve the effective `max_connections` for a URL given global default, optional per-request
/// explicit value, and per-host rules.
pub fn resolve_max_connections(
    url: &str,
    default_max: usize,
    explicit: Option<usize>,
    rules: &[HostConnectionRule],
) -> usize {
    if let Some(rule) = match_host_rule(url, rules) {
        let cap = rule.max_connections.max(1);
        match explicit {
            Some(n) => n.max(1).min(cap),
            None => cap,
        }
    } else {
        explicit.unwrap_or(default_max).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_and_wildcard_domains_safely() {
        assert!(matches_host_pattern("example.com", "EXAMPLE.COM"));
        assert!(!matches_host_pattern("example.com", "sub.example.com"));

        assert!(matches_host_pattern("*.example.com", "cdn.example.com"));
        assert!(matches_host_pattern("*.example.com", "a.b.example.com"));
        assert!(!matches_host_pattern("*.example.com", "example.com"));
        assert!(!matches_host_pattern("*.example.com", "badexample.com"));

        assert!(matches_host_pattern("127.0.0.1", "127.0.0.1"));
        assert!(matches_host_pattern("*", "anything.local"));
    }

    #[test]
    fn prioritizes_most_specific_rule_and_clamps_explicit_requests() {
        let rules = vec![
            HostConnectionRule::new("*", 6),
            HostConnectionRule::new("*.example.com", 4),
            HostConnectionRule::new("*.slow.example.com", 2),
            HostConnectionRule::new("dl.slow.example.com", 1),
        ];

        assert_eq!(
            resolve_max_connections("https://dl.slow.example.com/file.bin", 8, Some(8), &rules),
            1
        );
        assert_eq!(
            resolve_max_connections("https://cdn.slow.example.com/file.bin", 8, None, &rules),
            2
        );
        assert_eq!(
            resolve_max_connections("https://files.example.com/file.bin", 8, Some(2), &rules),
            2
        );
        assert_eq!(
            resolve_max_connections("https://other.org/file.bin", 8, None, &rules),
            6
        );
    }

    #[test]
    fn directory_path_prefix_matching_is_segment_safe_and_host_first() {
        let entries = vec![
            ("*.example.com", "/private/deep", "wildcard_deep"),
            ("files.example.com", "", "exact_root"),
            ("files.example.com", "/private", "exact_private"),
            ("files.example.com", "private/team/", "exact_team"),
        ];

        let pick = |u: &str| {
            select_best_host_and_path_match(u, &entries, |e| e.0, |e| e.1).map(|e| e.2)
        };

        // Host specificity wins over wildcard even when wildcard has longer path
        assert_eq!(
            pick("https://files.example.com/private/deep/a.zip"),
            Some("exact_private")
        );
        // Longest path prefix wins within same host
        assert_eq!(
            pick("https://files.example.com/private/team/b.zip"),
            Some("exact_team")
        );
        // Exact directory match without trailing file
        assert_eq!(
            pick("https://files.example.com/private"),
            Some("exact_private")
        );
        // Segment boundary safety: /private must NOT match /private2/a.zip -> falls back to root
        assert_eq!(
            pick("https://files.example.com/private2/a.zip"),
            Some("exact_root")
        );
        // Wildcard subdomain uses wildcard_deep when matching /private/deep
        assert_eq!(
            pick("https://cdn.example.com/private/deep/c.zip"),
            Some("wildcard_deep")
        );
        // Non-matching path on wildcard has no fallback
        assert_eq!(pick("https://cdn.example.com/public/c.zip"), None);
    }
}
