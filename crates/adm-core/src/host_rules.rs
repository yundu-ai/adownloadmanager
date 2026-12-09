//! Per-domain maximum concurrent connection limit rules (e.g. `example.com`, `*.cdn.example.com`).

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

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase()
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

/// Select the most specific matching item for `url_or_host`:
/// exact match > longest wildcard suffix > `*`.
pub fn select_best_host_match<'a, T>(
    url_or_host: &str,
    items: &'a [T],
    pattern_of: impl Fn(&'a T) -> &'a str,
) -> Option<&'a T> {
    let host = extract_host(url_or_host)?;
    let mut best: Option<(u8, usize, &'a T)> = None;

    for item in items {
        let pat = normalize_host(pattern_of(item));
        if !matches_host_pattern(&pat, &host) {
            continue;
        }
        let (rank, specificity) = if pat == "*" {
            (0u8, 0usize)
        } else if let Some(suffix) = pat.strip_prefix("*.") {
            (1u8, suffix.len())
        } else {
            (2u8, pat.len())
        };
        let better = match best {
            None => true,
            Some((b_rank, b_spec, _)) => (rank, specificity) > (b_rank, b_spec),
        };
        if better {
            best = Some((rank, specificity, item));
        }
    }

    best.map(|(_, _, item)| item)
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
///
/// - When a host rule matches (with cap `R = rule.max_connections.max(1)`):
///   - If the caller requested an explicit connection count `N`, clamp it to `N.max(1).min(R)`.
///   - Otherwise override the default with `R`.
/// - When no rule matches, use `explicit.unwrap_or(default_max).max(1)`.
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
}
