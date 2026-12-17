use adm_core::auth::crypto::base64_decode;
use adm_core::build_basic_header;
use adm_ipc::{
    extract_clipboard_entries, serialize_ef2, serialize_txt_urls, BatchDownloadItem,
    BatchTransferEntry, MessageBody,
};
use std::collections::HashMap;

use crate::manager::{infer_name_from_url, DownloadManager};

impl DownloadManager {
    pub(crate) async fn handle_batch_download(
        &self,
        items: Vec<BatchDownloadItem>,
        queue_id: Option<String>,
        category: Option<String>,
    ) -> MessageBody {
        self.enqueue_batch_items(items, queue_id, category, false)
            .await
    }

    pub(crate) async fn handle_batch_import_clipboard(
        &self,
        text: String,
        queue_id: Option<String>,
        category: Option<String>,
        start_now: bool,
    ) -> MessageBody {
        let entries = extract_clipboard_entries(&text);
        let items: Vec<BatchDownloadItem> = entries
            .into_iter()
            .map(|e| BatchDownloadItem {
                url: e.url,
                filename: e.filename,
                referer: e.referer,
                cookies: e.cookies,
                user_agent: e.user_agent,
                username: e.username,
                password: e.password,
                description: e.description,
                headers: e.headers,
            })
            .collect();
        self.enqueue_batch_items(items, queue_id, category, !start_now)
            .await
    }

    async fn enqueue_batch_items(
        &self,
        items: Vec<BatchDownloadItem>,
        queue_id: Option<String>,
        category: Option<String>,
        start_paused: bool,
    ) -> MessageBody {
        let mut task_ids = Vec::with_capacity(items.len());
        for item in items {
            let url = item.url.trim().to_string();
            if url.is_empty() {
                continue;
            }
            let mut headers = item.headers;
            if let Some(r) = item.referer.filter(|s| !s.trim().is_empty()) {
                headers.insert("Referer".into(), r);
            }
            if let Some(c) = item.cookies.filter(|s| !s.trim().is_empty()) {
                headers.insert("Cookie".into(), c);
            }
            if let Some(ua) = item.user_agent.filter(|s| !s.trim().is_empty()) {
                headers.insert("User-Agent".into(), ua);
            }
            if let Some(user) = item.username.filter(|s| !s.trim().is_empty()) {
                let has_auth = headers
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("authorization"));
                if !has_auth {
                    let pass = item.password.unwrap_or_default();
                    headers.insert("Authorization".into(), build_basic_header(&user, &pass));
                }
            }
            let explicit_name = item
                .filename
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let has_explicit_filename = explicit_name.is_some();
            let fname = explicit_name.unwrap_or_else(|| infer_name_from_url(&url));
            let tid = self
                .spawn_file_download_params(crate::manager::spawn::FileDownloadParams {
                    url,
                    filename: fname,
                    has_explicit_filename,
                    headers,
                    explicit_max_connections: None,
                    speed_limit_bps: None,
                    conflict_policy: None,
                    method: None,
                    post_body_b64: None,
                    category_override: category.clone(),
                    save_dir_override: None,
                    queue_id: queue_id.clone(),
                    start_paused,
                    known_total_bytes: None,
                    expected_checksum: None,
                    description: item
                        .description
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    proxy_override: None,
                    completion_action: None,
                    prefetch_handoff: None,
                    subtitle_attachments: None,
                })
                .await;
            task_ids.push(tid);
        }
        MessageBody::BatchDownloadResult {
            accepted_count: task_ids.len(),
            task_ids,
        }
    }

    pub(crate) async fn handle_export_tasks(
        &self,
        format: String,
        task_ids: Vec<String>,
        queue_id: Option<String>,
    ) -> MessageBody {
        let task_id_set: std::collections::HashSet<&str> =
            task_ids.iter().map(String::as_str).collect();
        let entries: Vec<BatchTransferEntry> = {
            let guard = self.tasks.read().await;
            let mut list: Vec<_> = guard.values().collect();
            list.sort_by_key(|e| (e.status.queue_order, e.created_at));
            list.into_iter()
                .filter(|e| {
                    if !task_id_set.is_empty() {
                        task_id_set.contains(e.status.task_id.as_str())
                    } else if let Some(ref qid) = queue_id {
                        &e.status.queue_id == qid
                    } else {
                        true
                    }
                })
                .map(|e| {
                    let find_hdr = |name: &str| -> Option<String> {
                        e.headers
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case(name))
                            .map(|(_, v)| v.clone())
                    };
                    let (username, password) = find_hdr("authorization")
                        .as_deref()
                        .and_then(parse_basic_auth_header)
                        .map(|(u, p)| (Some(u), Some(p)))
                        .unwrap_or((None, None));
                    BatchTransferEntry {
                        url: e.status.url.clone(),
                        filename: Some(e.status.filename.clone()),
                        referer: e.status.referer.clone().or_else(|| find_hdr("referer")),
                        cookies: find_hdr("cookie"),
                        user_agent: find_hdr("user-agent"),
                        username,
                        password,
                        description: e.status.description.clone(),
                        headers: HashMap::new(),
                    }
                })
                .collect()
        };
        let count = entries.len();
        let fmt_lower = format.trim().to_ascii_lowercase();
        let (norm_fmt, content) = if fmt_lower == "ef2" {
            ("ef2".to_string(), serialize_ef2(&entries))
        } else {
            ("txt".to_string(), serialize_txt_urls(&entries))
        };
        MessageBody::ExportedTasks {
            format: norm_fmt,
            content,
            count,
        }
    }
}

pub(crate) fn parse_basic_auth_header(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    let encoded = trimmed
        .strip_prefix("Basic ")
        .or_else(|| trimmed.strip_prefix("basic "))?;
    let bytes = base64_decode(encoded.trim())?;
    let text = String::from_utf8(bytes).ok()?;
    let (user, pass) = text.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}
