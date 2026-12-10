//! Bounded concurrent BFS static site crawler for Grabber Projects.

use adm_core::send_with_auth;
use adm_ipc::{GrabberDomainScope, GrabberProjectConfigDto, GrabberResourceDto};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE, COOKIE};
use reqwest::Method;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::Duration;
use tracing::info;
use url::Url;

use super::parser::{
    classify_resource_kind, extract_css_links, extract_html_links, is_within_domain_scope,
    normalize_crawl_url, safe_relative_path_and_filename, url_extension, ExtractedLink,
};
use crate::manager::DownloadManager;

const MAX_CRAWL_PAGES: usize = 500;
const MAX_CRAWL_PAGE_BYTES: usize = 10 * 1024 * 1024;

struct FetchedPage {
    url: Url,
    depth: u8,
    is_css: bool,
    mime: Option<String>,
    body: Vec<u8>,
    size_bytes: Option<u64>,
}

struct ProbeContext<'a> {
    start_url: &'a Url,
    config: &'a GrabberProjectConfigDto,
    client: &'a reqwest::Client,
    cookie_val: &'a Option<HeaderValue>,
    sem: &'a Arc<Semaphore>,
    cancel: &'a Arc<AtomicBool>,
    need_head_probe: bool,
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

fn headers_for_url(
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

async fn read_bounded_body(mut resp: reqwest::Response) -> Option<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_CRAWL_PAGE_BYTES {
            return None;
        }
    }
    let mut out = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        if out.len().saturating_add(chunk.len()) > MAX_CRAWL_PAGE_BYTES {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

impl DownloadManager {
    pub(super) async fn run_grabber_crawl(
        &self,
        project_id: String,
        run_id: u64,
        config: GrabberProjectConfigDto,
        cancel: Arc<AtomicBool>,
    ) {
        let Ok(start_url) = Url::parse(&config.start_url) else {
            self.finish_grabber(
                &project_id,
                run_id,
                "failed: invalid start_url".into(),
                0,
                vec![],
            )
            .await;
            return;
        };

        let client = self.current_engine().await.client().clone();
        let cookie_val = config
            .cookie_header
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|c| HeaderValue::from_str(c).ok());

        let concurrency = config.max_concurrency.clamp(1, 8);
        let sem = Arc::new(Semaphore::new(concurrency));
        let mut frontier: VecDeque<(Url, u8, bool)> = VecDeque::new();
        let mut visited_crawl: HashSet<String> = HashSet::new();
        let mut seen_assets: HashSet<String> = HashSet::new();
        let mut resources_map: HashMap<String, GrabberResourceDto> = HashMap::new();
        let mut pages_crawled = 0usize;

        visited_crawl.insert(normalize_crawl_url(&start_url));
        frontier.push_back((start_url.clone(), 0, false));

        let need_head_probe = config.min_size_bytes.is_some()
            || config.max_size_bytes.is_some()
            || !config.include_mime_prefixes.is_empty();

        while !frontier.is_empty() && pages_crawled < MAX_CRAWL_PAGES {
            if cancel.load(Ordering::SeqCst) {
                let res_list = sorted_resources(&resources_map);
                self.finish_grabber(&project_id, run_id, "stopped".into(), pages_crawled, res_list)
                    .await;
                return;
            }

            let batch_budget = (MAX_CRAWL_PAGES - pages_crawled).min(concurrency);
            let mut batch = Vec::with_capacity(batch_budget);
            for _ in 0..batch_budget {
                if let Some(item) = frontier.pop_front() {
                    batch.push(item);
                } else {
                    break;
                }
            }

            let mut fetch_set: JoinSet<Option<FetchedPage>> = JoinSet::new();
            for (idx, (cur_url, depth, is_css)) in batch.into_iter().enumerate() {
                let mgr = self.clone();
                let client = client.clone();
                let headers =
                    headers_for_url(&cur_url, &start_url, &cookie_val, config.domain_scope);
                let sem = sem.clone();
                let cancel_flag = cancel.clone();
                let use_site_logins = config.use_site_logins;
                let polite_delay_ms = config.polite_delay_ms;

                fetch_set.spawn(async move {
                    if cancel_flag.load(Ordering::SeqCst) {
                        return None;
                    }
                    let _permit = sem.acquire_owned().await.ok()?;
                    if polite_delay_ms > 0 && (idx > 0 || pages_crawled > 0) {
                        tokio::time::sleep(Duration::from_millis(polite_delay_ms)).await;
                    }
                    if cancel_flag.load(Ordering::SeqCst) {
                        return None;
                    }
                    let auth = if use_site_logins {
                        mgr.resolve_site_auth(cur_url.as_str()).await
                    } else {
                        None
                    };
                    let resp = send_with_auth(
                        &client,
                        &Method::GET,
                        cur_url.as_str(),
                        &headers,
                        None,
                        auth.as_ref(),
                        Some(Duration::from_secs(10)),
                    )
                    .await
                    .ok()?;
                    if !resp.status().is_success() {
                        return None;
                    }
                    let mime = extract_mime(resp.headers());
                    let content_len = resp.content_length();
                    let is_text_like = is_css
                        || mime.as_deref().is_some_and(|m| {
                            m.contains("html") || m.contains("xhtml") || m.contains("css")
                        });
                    let body = if is_text_like {
                        read_bounded_body(resp).await?
                    } else {
                        Vec::new()
                    };
                    let size_bytes = if is_text_like {
                        Some(body.len() as u64)
                    } else {
                        content_len
                    };
                    Some(FetchedPage {
                        url: cur_url,
                        depth,
                        is_css,
                        mime,
                        body,
                        size_bytes,
                    })
                });
            }

            let mut pending_assets: Vec<(ExtractedLink, String, u8)> = Vec::new();

            while let Some(joined) = fetch_set.join_next().await {
                if cancel.load(Ordering::SeqCst) {
                    fetch_set.abort_all();
                    break;
                }
                let Ok(Some(page)) = joined else {
                    continue;
                };

                let is_html_resp = page
                    .mime
                    .as_deref()
                    .is_some_and(|m| m.contains("html") || m.contains("xhtml"));
                let is_css_resp =
                    page.is_css || page.mime.as_deref().is_some_and(|m| m.contains("css"));

                if is_html_resp || is_css_resp {
                    pages_crawled += 1;
                }

                let kind = classify_resource_kind(
                    &page.url,
                    page.mime.as_deref(),
                    if is_css_resp { "style" } else { "page" },
                );
                let (rel, fname) =
                    safe_relative_path_and_filename(&page.url, &start_url, is_html_resp);
                let self_res = GrabberResourceDto {
                    url: normalize_crawl_url(&page.url),
                    relative_path: rel,
                    filename: fname,
                    resource_kind: kind,
                    mime: page.mime.clone(),
                    size_bytes: page.size_bytes,
                    depth: page.depth,
                };
                if resource_matches_filters(&self_res, &page.url, &config) {
                    resources_map.insert(self_res.url.clone(), self_res);
                }

                if (is_html_resp || is_css_resp) && page.depth < config.max_depth {
                    let text = String::from_utf8_lossy(&page.body);
                    let links = if is_css_resp {
                        extract_css_links(&text, &page.url)
                    } else {
                        extract_html_links(&text, &page.url)
                    };

                    for link in links {
                        if !is_within_domain_scope(&link.url, &start_url, config.domain_scope, false)
                        {
                            continue;
                        }
                        let norm = normalize_crawl_url(&link.url);
                        let next_depth = if link.is_css && !is_css_resp {
                            page.depth
                        } else {
                            page.depth + 1
                        };
                        let can_traverse =
                            is_within_domain_scope(&link.url, &start_url, config.domain_scope, true);

                        if (link.is_page_link || link.is_css) && can_traverse {
                            if visited_crawl.insert(norm) {
                                frontier.push_back((link.url, next_depth, link.is_css));
                            }
                        } else if !link.is_page_link && seen_assets.insert(norm.clone()) {
                            pending_assets.push((link, norm, page.depth + 1));
                        }
                    }
                }
            }

            if !pending_assets.is_empty() && !cancel.load(Ordering::SeqCst) {
                let pctx = ProbeContext {
                    start_url: &start_url,
                    config: &config,
                    client: &client,
                    cookie_val: &cookie_val,
                    sem: &sem,
                    cancel: &cancel,
                    need_head_probe,
                };
                self.probe_and_record_assets(pending_assets, &pctx, &mut resources_map)
                    .await;
            }

            let partial = sorted_resources(&resources_map);
            self.update_grabber_progress(&project_id, run_id, pages_crawled, partial)
                .await;
        }

        let final_state = if cancel.load(Ordering::SeqCst) {
            "stopped"
        } else {
            "completed"
        };
        let final_resources = sorted_resources(&resources_map);
        info!(
            project_id = %project_id,
            pages_crawled,
            resources = final_resources.len(),
            state = final_state,
            "grabber project finished"
        );
        self.finish_grabber(
            &project_id,
            run_id,
            final_state.into(),
            pages_crawled,
            final_resources,
        )
        .await;
    }

    async fn probe_and_record_assets(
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
                if resource_matches_filters(&item, &link.url, pctx.config) {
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
                if resource_matches_filters(&item, &url, pctx.config) {
                    resources_map.insert(norm, item);
                }
            }
        }
    }
}

fn extract_mime(headers: &HeaderMap) -> Option<String> {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
}

fn sorted_resources(map: &HashMap<String, GrabberResourceDto>) -> Vec<GrabberResourceDto> {
    let mut out: Vec<GrabberResourceDto> = map.values().cloned().collect();
    out.sort_by(|a, b| {
        a.relative_path
            .cmp(&b.relative_path)
            .then_with(|| a.url.cmp(&b.url))
    });
    out
}

fn resource_matches_filters(
    res: &GrabberResourceDto,
    url: &Url,
    cfg: &GrabberProjectConfigDto,
) -> bool {
    if !cfg.include_extensions.is_empty() {
        let ext = url_extension(url).unwrap_or_default();
        if !cfg.include_extensions.iter().any(|e| e == &ext) {
            return false;
        }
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
