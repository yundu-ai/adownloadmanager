//! Asset HEAD probing and host-scoped Cookie attachment for Grabber Projects.

use adm_core::send_with_auth;
use adm_ipc::{GrabberDomainScope, GrabberProjectConfigDto, GrabberResourceDto};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE, COOKIE};
use reqwest::Method;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::Duration;
use url::Url;

use super::filters::resource_matches_filters;
use super::parser::{
    classify_resource_kind, is_within_domain_scope, safe_relative_path_and_filename, ExtractedLink,
};
use crate::manager::DownloadManager;

pub(super) struct ProbeContext<'a> {
    pub start_url: &'a Url,
    pub config: &'a GrabberProjectConfigDto,
    pub client: &'a reqwest::Client,
    pub cookie_val: &'a Option<HeaderValue>,
    pub sem: &'a Arc<Semaphore>,
    pub cancel: &'a Arc<AtomicBool>,
    pub need_head_probe: bool,
}

/// Only send project cookies to the starting host (or its subdomains when `IncludeSubdomains` is set).
pub(super) fn should_attach_cookie(
    target: &Url,
    start: &Url,
    scope: GrabberDomainScope,
) -> bool {
    let cookie_scope = match scope {
        GrabberDomainScope::IncludeSubdomains => GrabberDomainScope::IncludeSubdomains,
        GrabberDomainScope::SameHost | GrabberDomainScope::AllowExternalResources => {
            GrabberDomainScope::SameHost
        }
    };
    is_within_domain_scope(target, start, cookie_scope, false)
}

pub(super) fn headers_for_url(
    target: &Url,
    start: &Url,
    cookie_val: &Option<HeaderValue>,
    scope: GrabberDomainScope,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(cv) = cookie_val {
        if should_attach_cookie(target, start, scope) {
            headers.insert(COOKIE, cv.clone());
        }
    }
    headers
}

pub(super) fn extract_mime(headers: &HeaderMap) -> Option<String> {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
}

impl DownloadManager {
    pub(super) async fn probe_and_record_assets(
        &self,
        pending: Vec<(ExtractedLink, String, u8)>,
        pctx: &ProbeContext<'_>,
        resources_map: &mut HashMap<String, GrabberResourceDto>,
    ) {
        if !pctx.need_head_probe {
            for (link, norm, depth) in pending {
                let kind = classify_resource_kind(&link.url, None, link.hint_kind);
                let (rel, fname) = safe_relative_path_and_filename(&link.url, pctx.start_url, false);
                let item = GrabberResourceDto {
                    url: norm.clone(),
                    relative_path: rel,
                    filename: fname,
                    resource_kind: kind,
                    mime: None,
                    size_bytes: None,
                    depth,
                };
                if resource_matches_filters(&item, &link.url, pctx.start_url, pctx.config) {
                    resources_map.insert(norm, item);
                }
            }
            return;
        }

        let mut head_set: JoinSet<Option<(String, Url, GrabberResourceDto)>> = JoinSet::new();
        for (link, norm, depth) in pending {
            let mgr = self.clone();
            let client = pctx.client.clone();
            let headers = headers_for_url(
                &link.url,
                pctx.start_url,
                pctx.cookie_val,
                pctx.config.domain_scope,
            );
            let sem = pctx.sem.clone();
            let cancel_flag = pctx.cancel.clone();
            let start = pctx.start_url.clone();
            let use_site_logins = pctx.config.use_site_logins;

            head_set.spawn(async move {
                if cancel_flag.load(Ordering::SeqCst) {
                    return None;
                }
                let _permit = sem.acquire_owned().await.ok()?;
                let auth = if use_site_logins {
                    mgr.resolve_site_auth(link.url.as_str()).await
                } else {
                    None
                };
                let (mut res_mime, mut res_size) = (None, None);
                if let Ok(head_resp) = send_with_auth(
                    &client,
                    &Method::HEAD,
                    link.url.as_str(),
                    &headers,
                    None,
                    auth.as_ref(),
                    Some(Duration::from_secs(5)),
                )
                .await
                {
                    if head_resp.status().is_success() {
                        res_mime = extract_mime(head_resp.headers());
                        res_size = head_resp
                            .headers()
                            .get(CONTENT_LENGTH)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|s| s.parse::<u64>().ok());
                    }
                }
                let kind = classify_resource_kind(&link.url, res_mime.as_deref(), link.hint_kind);
                let (rel, fname) = safe_relative_path_and_filename(&link.url, &start, false);
                let item = GrabberResourceDto {
                    url: norm.clone(),
                    relative_path: rel,
                    filename: fname,
                    resource_kind: kind,
                    mime: res_mime,
                    size_bytes: res_size,
                    depth,
                };
                Some((norm, link.url, item))
            });
        }

        while let Some(joined) = head_set.join_next().await {
            if pctx.cancel.load(Ordering::SeqCst) {
                head_set.abort_all();
                break;
            }
            if let Ok(Some((norm, url, item))) = joined {
                if resource_matches_filters(&item, &url, pctx.start_url, pctx.config) {
                    resources_map.insert(norm, item);
                }
            }
        }
    }
}
