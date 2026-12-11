//! Advanced Grabber crawl boundaries, wildcard matching, and file filters.

use adm_ipc::{GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberResourceDto};
use std::collections::HashSet;
use url::Url;

use super::parser::{is_within_domain_scope, url_extension};

/// Case-insensitive wildcard matcher where `*` matches zero or more characters.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star_idx {
            pi = s + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn matches_any_wildcard(patterns: &[String], text: &str) -> bool {
    patterns.iter().any(|p| {
        let trimmed = p.trim();
        !trimmed.is_empty() && wildcard_match(trimmed, text)
    })
}

/// Compute the directory prefix (ending with `/`) of `start_url`.
pub fn start_directory_prefix(start_url: &Url) -> String {
    let path = start_url.path();
    if path.is_empty() || path == "/" {
        return "/".to_string();
    }
    if path.ends_with('/') {
        path.to_string()
    } else if let Some(idx) = path.rfind('/') {
        path[..=idx].to_string()
    } else {
        "/".to_string()
    }
}

/// Returns `true` if `candidate` is either on a different host or resides at/below
/// `start_url`'s directory prefix on the same host.
pub fn is_within_start_directory(candidate: &Url, start_url: &Url) -> bool {
    let same_host = candidate
        .host_str()
        .zip(start_url.host_str())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    if !same_host {
        return true;
    }
    let prefix = start_directory_prefix(start_url);
    if prefix == "/" {
        return true;
    }
    let cand_path = candidate.path();
    cand_path.starts_with(&prefix) || cand_path == prefix.trim_end_matches('/')
}

/// Returns `true` if `candidate` belongs to the "current site" (start host, or subdomain when
/// `domain_scope` is `IncludeSubdomains` or `AllowExternalResources`).
pub fn is_current_site_host(candidate: &Url, start: &Url, scope: GrabberDomainScope) -> bool {
    is_within_domain_scope(candidate, start, scope, true)
}

/// Returns `true` if duplicate `(filename.to_lowercase(), size_bytes)` hiding is effective.
/// Automatically disabled when `layout_mode == GrabberLayoutMode::MirrorDirectory`.
pub fn should_dedup_duplicates(cfg: &GrabberProjectConfigDto) -> bool {
    cfg.hide_duplicate_files && cfg.layout_mode != GrabberLayoutMode::MirrorDirectory
}

/// Check whether a discovered link is allowed to be crawled or probed given domain scope,
/// `external_max_depth`, `forbid_parent_directory`, and domain/path exclusion patterns.
pub fn is_link_allowed(
    candidate: &Url,
    start_url: &Url,
    cfg: &GrabberProjectConfigDto,
    is_page_traversal: bool,
) -> bool {
    if !matches!(candidate.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = candidate.host_str() else {
        return false;
    };
    if cfg.forbid_parent_directory && !is_within_start_directory(candidate, start_url) {
        return false;
    }
    if !cfg.exclude_domain_patterns.is_empty()
        && matches_any_wildcard(&cfg.exclude_domain_patterns, host)
    {
        return false;
    }
    if !cfg.exclude_path_patterns.is_empty()
        && matches_any_wildcard(&cfg.exclude_path_patterns, candidate.path())
    {
        return false;
    }

    let current_site = is_current_site_host(candidate, start_url, cfg.domain_scope);
    if current_site {
        return true;
    }

    // External host handling:
    if is_page_traversal {
        if cfg.external_max_depth == 0 {
            return false;
        }
    } else if cfg.domain_scope != GrabberDomainScope::AllowExternalResources
        && cfg.external_max_depth == 0
    {
        return false;
    }

    if !cfg.include_domain_patterns.is_empty()
        && !matches_any_wildcard(&cfg.include_domain_patterns, host)
    {
        return false;
    }
    true
}

fn filename_extension(filename: &str) -> Option<String> {
    let dot = filename.rfind('.')?;
    if dot == 0 || dot + 1 >= filename.len() {
        return None;
    }
    Some(filename[dot + 1..].to_ascii_lowercase())
}

/// Evaluate all file & boundary filters against a discovered `GrabberResourceDto`.
pub fn resource_matches_filters(
    res: &GrabberResourceDto,
    url: &Url,
    start_url: &Url,
    cfg: &GrabberProjectConfigDto,
) -> bool {
    if cfg.forbid_parent_directory && !is_within_start_directory(url, start_url) {
        return false;
    }
    let host = url.host_str().unwrap_or("");
    if !cfg.include_domain_patterns.is_empty()
        && !matches_any_wildcard(&cfg.include_domain_patterns, host)
    {
        return false;
    }
    if !cfg.exclude_domain_patterns.is_empty()
        && matches_any_wildcard(&cfg.exclude_domain_patterns, host)
    {
        return false;
    }
    let path = url.path();
    if !cfg.include_path_patterns.is_empty()
        && !matches_any_wildcard(&cfg.include_path_patterns, path)
    {
        return false;
    }
    if !cfg.exclude_path_patterns.is_empty()
        && matches_any_wildcard(&cfg.exclude_path_patterns, path)
    {
        return false;
    }

    let ext = url_extension(url)
        .or_else(|| (res.resource_kind == "page").then(|| filename_extension(&res.filename)).flatten())
        .unwrap_or_default();

    if !cfg.exclude_extensions.is_empty()
        && !ext.is_empty()
        && cfg
            .exclude_extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&ext))
    {
        return false;
    }
    if !cfg.include_extensions.is_empty()
        && !cfg
            .include_extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&ext))
    {
        return false;
    }
    if !cfg.filename_patterns.is_empty()
        && !matches_any_wildcard(&cfg.filename_patterns, &res.filename)
    {
        return false;
    }
    if !cfg.include_mime_prefixes.is_empty() {
        let mime = res.mime.as_deref().unwrap_or("");
        if !cfg
            .include_mime_prefixes
            .iter()
            .any(|p| mime.starts_with(&p.to_ascii_lowercase()))
        {
            return false;
        }
    }
    if let Some(min_sz) = cfg.min_size_bytes {
        if res.size_bytes.is_none_or(|sz| sz < min_sz) {
            return false;
        }
    }
    if let Some(max_sz) = cfg.max_size_bytes {
        if res.size_bytes.is_some_and(|sz| sz > max_sz) {
            return false;
        }
    }
    true
}

/// Hide resources discovered at different URLs sharing identical `(filename.to_lowercase(), size_bytes)`
/// when size is known. Automatically disabled in `MirrorDirectory` mode.
pub fn dedup_resources_by_name_and_size(
    resources: Vec<GrabberResourceDto>,
    cfg: &GrabberProjectConfigDto,
) -> Vec<GrabberResourceDto> {
    if !should_dedup_duplicates(cfg) {
        return resources;
    }
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    let mut out = Vec::with_capacity(resources.len());
    for res in resources {
        if let Some(sz) = res.size_bytes {
            let key = (res.filename.to_ascii_lowercase(), sz);
            if !seen.insert(key) {
                continue;
            }
        }
        out.push(res);
    }
    out
}
