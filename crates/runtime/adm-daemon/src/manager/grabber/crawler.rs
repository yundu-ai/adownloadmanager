//! Bounded concurrent BFS static site crawler for Grabber Projects.

use adm_core::send_with_auth;
use adm_ipc::{GrabberProjectConfigDto, GrabberResourceDto};
use reqwest::header::HeaderValue;
use reqwest::Method;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::Duration;
use tracing::info;
use url::Url;

use super::filters::{
    dedup_resources_by_name_and_size, is_current_site_host, is_link_allowed,
    resource_matches_filters, should_dedup_duplicates,
};
use super::parser::{
    classify_resource_kind, extract_css_links, extract_html_links, normalize_crawl_url,
    safe_relative_path_and_filename, ExtractedLink,
};
use super::probe::{extract_mime, headers_for_url, ProbeContext};
use crate::manager::DownloadManager;

const MAX_CRAWL_PAGES: usize = 500;
const MAX_CRAWL_PAGE_BYTES: usize = 10 * 1024 * 1024;

struct CrawlItem {
    url: Url,
    depth: u8,
    ext_depth: u8,
    is_css: bool,
    is_external: bool,
}

struct FetchedPage {
    url: Url,
    depth: u8,
    ext_depth: u8,
    is_css: bool,
    is_external: bool,
    mime: Option<String>,
    body: Vec<u8>,
    size_bytes: Option<u64>,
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
        let mut frontier: VecDeque<CrawlItem> = VecDeque::new();
        let mut visited_crawl: HashSet<String> = HashSet::new();
        let mut seen_assets: HashSet<String> = HashSet::new();
        let mut resources_map: HashMap<String, GrabberResourceDto> = HashMap::new();
        let mut pages_crawled = 0usize;

        visited_crawl.insert(normalize_crawl_url(&start_url));
        frontier.push_back(CrawlItem {
            url: start_url.clone(),
            depth: 0,
            ext_depth: 0,
            is_css: false,
            is_external: false,
        });

        let need_head_probe = config.min_size_bytes.is_some()
            || config.max_size_bytes.is_some()
            || !config.include_mime_prefixes.is_empty()
            || should_dedup_duplicates(&config);

        while !frontier.is_empty() && pages_crawled < MAX_CRAWL_PAGES {
            if cancel.load(Ordering::SeqCst) {
                let res_list = finalize_resource_list(&resources_map, &config);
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
            for (idx, item) in batch.into_iter().enumerate() {
                let mgr = self.clone();
                let client = client.clone();
                let headers =
                    headers_for_url(&item.url, &start_url, &cookie_val, config.domain_scope);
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
                        mgr.resolve_site_auth(item.url.as_str()).await
                    } else {
                        None
                    };
                    let resp = send_with_auth(
                        &client,
                        &Method::GET,
                        item.url.as_str(),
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
                    let is_text_like = item.is_css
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
                        url: item.url,
                        depth: item.depth,
                        ext_depth: item.ext_depth,
                        is_css: item.is_css,
                        is_external: item.is_external,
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
                if resource_matches_filters(&self_res, &page.url, &start_url, &config) {
                    resources_map.insert(self_res.url.clone(), self_res);
                }

                let can_expand = (is_html_resp || is_css_resp)
                    && if page.is_external {
                        page.ext_depth <= config.external_max_depth
                    } else {
                        page.depth < config.max_depth
                    };

                if can_expand {
                    let text = String::from_utf8_lossy(&page.body);
                    let links = if is_css_resp {
                        extract_css_links(&text, &page.url)
                    } else {
                        extract_html_links(&text, &page.url)
                    };

                    for link in links {
                        let norm = normalize_crawl_url(&link.url);
                        let link_is_external =
                            !is_current_site_host(&link.url, &start_url, config.domain_scope);

                        if link.is_page_link || link.is_css {
                            if is_link_allowed(&link.url, &start_url, &config, true) {
                                if !page.is_external && !link_is_external {
                                    let next_depth = if link.is_css && !is_css_resp {
                                        page.depth
                                    } else {
                                        page.depth + 1
                                    };
                                    if visited_crawl.insert(norm) {
                                        frontier.push_back(CrawlItem {
                                            url: link.url,
                                            depth: next_depth,
                                            ext_depth: 0,
                                            is_css: link.is_css,
                                            is_external: false,
                                        });
                                    }
                                } else {
                                    let next_ext_depth = if !page.is_external {
                                        1
                                    } else if link.is_css && !is_css_resp {
                                        page.ext_depth
                                    } else {
                                        page.ext_depth + 1
                                    };
                                    if next_ext_depth <= config.external_max_depth
                                        && visited_crawl.insert(norm)
                                    {
                                        frontier.push_back(CrawlItem {
                                            url: link.url,
                                            depth: page.depth.saturating_add(1),
                                            ext_depth: next_ext_depth,
                                            is_css: link.is_css,
                                            is_external: true,
                                        });
                                    }
                                }
                            } else if link.is_css
                                && is_link_allowed(&link.url, &start_url, &config, false)
                                && seen_assets.insert(norm.clone())
                            {
                                pending_assets.push((link, norm, page.depth.saturating_add(1)));
                            }
                        } else if is_link_allowed(&link.url, &start_url, &config, false)
                            && seen_assets.insert(norm.clone())
                        {
                            pending_assets.push((link, norm, page.depth.saturating_add(1)));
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

            let partial = finalize_resource_list(&resources_map, &config);
            self.update_grabber_progress(&project_id, run_id, pages_crawled, partial)
                .await;
        }

        let final_state = if cancel.load(Ordering::SeqCst) {
            "stopped"
        } else {
            "completed"
        };
        let final_resources = finalize_resource_list(&resources_map, &config);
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
            final_resources.clone(),
        )
        .await;

        if final_state == "completed" && config.auto_download && !final_resources.is_empty() {
            let urls: Vec<String> = final_resources.iter().map(|r| r.url.clone()).collect();
            let _ = self
                .enqueue_grabber_resources(&project_id, &urls, None, None, None)
                .await;
        }
    }
}

fn finalize_resource_list(
    map: &HashMap<String, GrabberResourceDto>,
    cfg: &GrabberProjectConfigDto,
) -> Vec<GrabberResourceDto> {
    let mut out: Vec<GrabberResourceDto> = map.values().cloned().collect();
    out.sort_by(|a, b| {
        a.relative_path
            .cmp(&b.relative_path)
            .then_with(|| a.url.cmp(&b.url))
    });
    dedup_resources_by_name_and_size(out, cfg)
}
