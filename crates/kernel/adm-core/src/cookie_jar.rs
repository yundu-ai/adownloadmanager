//! Lightweight, per-task isolated HTTP cookie jar for redirect chains & segment fetches.
//!
//! Each `DownloadEngine::download` (and `preview_remote_zip`) call instantiates its own
//! `TaskCookieJar` — cookies captured during one task's redirects NEVER leak into another task
//! or mutate shared HTTP clients.

use reqwest::header::{HeaderMap, HeaderValue, COOKIE, SET_COOKIE};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use url::Url;

use crate::http_date::parse_http_date;

#[derive(Debug, Clone)]
struct StoredCookie {
    name: String,
    value: String,
    domain: String,
    host_only: bool,
    path: String,
    secure: bool,
    expires_at: Option<SystemTime>,
}

/// Task-scoped HTTP cookie container capturing `Set-Cookie` headers across redirect hops and
/// merging matching cookies into outgoing requests without clobbering caller-supplied cookies.
#[derive(Debug, Default)]
pub struct TaskCookieJar {
    cookies: Mutex<Vec<StoredCookie>>,
}

impl TaskCookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Capture all `Set-Cookie` response headers emitted by `request_url`.
    pub fn store_from_response(&self, request_url: &Url, headers: &HeaderMap) {
        self.store_from_response_at(request_url, headers, SystemTime::now());
    }

    pub(crate) fn store_from_response_at(
        &self,
        request_url: &Url,
        headers: &HeaderMap,
        now: SystemTime,
    ) {
        let Some(req_host) = normalized_host(request_url) else {
            return;
        };
        let default_path = default_cookie_path(request_url.path());

        let mut guard = self.cookies.lock().unwrap();
        for val in headers.get_all(SET_COOKIE) {
            let Ok(raw) = val.to_str() else {
                continue;
            };
            let Some(parsed) = parse_set_cookie(raw, &req_host, &default_path, now) else {
                continue;
            };
            let expired = parsed.expires_at.is_some_and(|exp| exp <= now);
            guard.retain(|existing| {
                !(existing.name == parsed.name
                    && existing.domain == parsed.domain
                    && existing.path == parsed.path)
            });
            if !expired {
                guard.push(parsed);
            }
        }
    }

    /// Return all non-expired cookies matching `url`, ordered by most-specific path first.
    pub fn matching_cookies(&self, url: &Url) -> Vec<(String, String)> {
        self.matching_cookies_at(url, SystemTime::now())
    }

    pub(crate) fn matching_cookies_at(&self, url: &Url, now: SystemTime) -> Vec<(String, String)> {
        let Some(req_host) = normalized_host(url) else {
            return Vec::new();
        };
        let is_https = url.scheme().eq_ignore_ascii_case("https");
        let req_path = if url.path().is_empty() { "/" } else { url.path() };

        let guard = self.cookies.lock().unwrap();
        let mut matched: Vec<&StoredCookie> = guard
            .iter()
            .filter(|c| {
                if c.expires_at.is_some_and(|exp| exp <= now) {
                    return false;
                }
                if c.secure && !is_https {
                    return false;
                }
                domain_matches(&req_host, &c.domain, c.host_only) && path_matches(req_path, &c.path)
            })
            .collect();

        // RFC 6265 §5.4: longer paths first, preserving insertion order for equal path lengths.
        matched.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
        matched
            .into_iter()
            .map(|c| (c.name.clone(), c.value.clone()))
            .collect()
    }

    /// Merge matching jar cookies into `headers`'s `Cookie` header:
    /// - Caller cookies with different names are preserved verbatim.
    /// - Caller cookies with the same name as a jar cookie are updated to the jar's value.
    pub fn apply_to_headers(&self, url: &Url, headers: &mut HeaderMap) {
        let jar_cookies = self.matching_cookies(url);
        if jar_cookies.is_empty() {
            return;
        }

        let mut merged: Vec<(String, String)> = Vec::new();
        for hv in headers.get_all(COOKIE) {
            if let Ok(s) = hv.to_str() {
                for pair in s.split(';') {
                    let trimmed = pair.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Some((k, v)) = trimmed.split_once('=') {
                        let name = k.trim().to_string();
                        if !name.is_empty() {
                            merged.push((name, v.trim().to_string()));
                        }
                    }
                }
            }
        }

        let jar_names: std::collections::HashSet<&str> =
            jar_cookies.iter().map(|(k, _)| k.as_str()).collect();
        merged.retain(|(k, _)| !jar_names.contains(k.as_str()));
        merged.extend(jar_cookies);

        if merged.is_empty() {
            return;
        }

        let combined = merged
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        if let Ok(hv) = HeaderValue::from_str(&combined) {
            headers.insert(COOKIE, hv);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.lock().unwrap().is_empty()
    }
}

fn normalized_host(url: &Url) -> Option<String> {
    url.host_str()
        .map(|h| h.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase())
        .filter(|h| !h.is_empty())
}

fn is_ip_host(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok()
}

/// RFC 6265 §5.1.4 default-path calculation.
fn default_cookie_path(req_path: &str) -> String {
    if !req_path.starts_with('/') {
        return "/".to_string();
    }
    match req_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(idx) => req_path[..idx].to_string(),
    }
}

/// RFC 6265 §5.1.3 domain-match.
fn domain_matches(req_host: &str, cookie_domain: &str, host_only: bool) -> bool {
    if req_host == cookie_domain {
        return true;
    }
    if host_only || is_ip_host(req_host) || is_ip_host(cookie_domain) {
        return false;
    }
    req_host.len() > cookie_domain.len()
        && req_host.ends_with(cookie_domain)
        && req_host.as_bytes()[req_host.len() - cookie_domain.len() - 1] == b'.'
}

/// RFC 6265 §5.1.4 path-match.
fn path_matches(req_path: &str, cookie_path: &str) -> bool {
    if req_path == cookie_path {
        return true;
    }
    if req_path.starts_with(cookie_path) {
        if cookie_path.ends_with('/') {
            return true;
        }
        return req_path.as_bytes().get(cookie_path.len()) == Some(&b'/');
    }
    false
}

fn parse_set_cookie(
    raw: &str,
    req_host: &str,
    default_path: &str,
    now: SystemTime,
) -> Option<StoredCookie> {
    let mut parts = raw.split(';');
    let name_val = parts.next()?.trim();
    let (raw_name, raw_val) = name_val.split_once('=')?;
    let name = raw_name.trim();
    if name.is_empty() {
        return None;
    }
    let value = raw_val.trim().to_string();

    let mut domain = req_host.to_string();
    let mut host_only = true;
    let mut path = default_path.to_string();
    let mut secure = false;
    let mut max_age: Option<i64> = None;
    let mut expires: Option<SystemTime> = None;

    for attr in parts {
        let trimmed = attr.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "domain" => {
                    let clean = val
                        .trim_start_matches('.')
                        .trim_end_matches('.')
                        .to_ascii_lowercase();
                    if clean.is_empty() {
                        continue;
                    }
                    // Reject cross-domain cookie injection (RFC 6265 §5.3 step 6).
                    if !domain_matches(req_host, &clean, false) {
                        return None;
                    }
                    domain = clean;
                    host_only = false;
                }
                "path" => {
                    if val.starts_with('/') {
                        path = val.to_string();
                    }
                }
                "max-age" => {
                    if let Ok(secs) = val.parse::<i64>() {
                        max_age = Some(secs);
                    }
                }
                "expires" => {
                    if let Some(ts) = parse_http_date(val) {
                        expires = Some(ts);
                    }
                }
                _ => {}
            }
        } else if trimmed.eq_ignore_ascii_case("secure") {
            secure = true;
        }
    }

    // RFC 6265 §5.3: Max-Age takes precedence over Expires.
    let expires_at = if let Some(secs) = max_age {
        if secs <= 0 {
            Some(now)
        } else {
            now.checked_add(Duration::from_secs(secs as u64))
        }
    } else {
        expires
    };

    Some(StoredCookie {
        name: name.to_string(),
        value,
        domain,
        host_only,
        path,
        secure,
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_caller_cookies_without_clobbering_and_updates_same_name() {
        let jar = TaskCookieJar::new();
        let hop1 = Url::parse("https://cdn.example.com/start/dl").unwrap();
        let mut resp_hdrs = HeaderMap::new();
        resp_hdrs.append(
            SET_COOKIE,
            HeaderValue::from_static("sid=new_token; Domain=.example.com; Path=/"),
        );
        resp_hdrs.append(
            SET_COOKIE,
            HeaderValue::from_static("hop1=yes==; Path=/files; Secure"),
        );
        jar.store_from_response(&hop1, &resp_hdrs);

        let hop2 = Url::parse("https://files.example.com/files/archive.zip").unwrap();
        let mut out = HeaderMap::new();
        out.insert(COOKIE, HeaderValue::from_static("caller=keep; sid=old"));
        jar.apply_to_headers(&hop2, &mut out);

        // `hop1` was host-only for cdn.example.com so it does NOT leak to files.example.com,
        // while `sid` (Domain=.example.com) updates `sid=old` and keeps `caller=keep`.
        assert_eq!(
            out.get(COOKIE).unwrap().to_str().unwrap(),
            "caller=keep; sid=new_token"
        );

        // On cdn.example.com over https under /files, both apply
        let hop2_same = Url::parse("https://cdn.example.com/files/data.bin").unwrap();
        let mut out2 = HeaderMap::new();
        out2.insert(COOKIE, HeaderValue::from_static("caller=keep"));
        jar.apply_to_headers(&hop2_same, &mut out2);
        assert_eq!(
            out2.get(COOKIE).unwrap().to_str().unwrap(),
            "caller=keep; hop1=yes==; sid=new_token"
        );

        // Secure cookie is withheld over plain HTTP
        let plain_http = Url::parse("http://cdn.example.com/files/data.bin").unwrap();
        let mut out3 = HeaderMap::new();
        jar.apply_to_headers(&plain_http, &mut out3);
        assert_eq!(out3.get(COOKIE).unwrap().to_str().unwrap(), "sid=new_token");
    }

    #[test]
    fn rejects_cross_domain_cookie_and_respects_max_age_zero_deletion() {
        let jar = TaskCookieJar::new();
        let u = Url::parse("http://a.example.com/app/v1").unwrap();
        let mut hdrs = HeaderMap::new();
        hdrs.append(
            SET_COOKIE,
            HeaderValue::from_static("evil=1; Domain=other.com; Path=/"),
        );
        hdrs.append(
            SET_COOKIE,
            HeaderValue::from_static("session=abc; Path=/app"),
        );
        jar.store_from_response(&u, &hdrs);
        assert_eq!(
            jar.matching_cookies(&Url::parse("http://a.example.com/app/file").unwrap()),
            vec![("session".to_string(), "abc".to_string())]
        );
        // Path boundary check: `/app2` must NOT match `/app`
        assert!(jar
            .matching_cookies(&Url::parse("http://a.example.com/app2/file").unwrap())
            .is_empty());

        // Max-Age=0 removes cookie
        let mut del = HeaderMap::new();
        del.append(
            SET_COOKIE,
            HeaderValue::from_static("session=; Path=/app; Max-Age=0"),
        );
        jar.store_from_response(&u, &del);
        assert!(jar.is_empty());
    }

    #[test]
    fn apply_to_headers_preserves_longest_path_first_for_same_name_cookies() {
        let jar = TaskCookieJar::new();
        let u = Url::parse("https://cdn.example.com/a/b/file.bin").unwrap();
        let mut resp_hdrs = HeaderMap::new();
        resp_hdrs.append(SET_COOKIE, HeaderValue::from_static("sid=root; Path=/"));
        resp_hdrs.append(SET_COOKIE, HeaderValue::from_static("sid=deep; Path=/a/b"));
        jar.store_from_response(&u, &resp_hdrs);

        let mut out = HeaderMap::new();
        out.insert(COOKIE, HeaderValue::from_static("caller=1; sid=stale"));
        jar.apply_to_headers(&u, &mut out);

        assert_eq!(
            out.get(COOKIE).unwrap().to_str().unwrap(),
            "caller=1; sid=deep; sid=root"
        );
    }
}
