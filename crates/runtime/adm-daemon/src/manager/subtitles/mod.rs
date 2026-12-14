mod companion;
pub mod fallback;

use adm_ipc::{
    filter_non_sensitive_headers, DownloadSubtitlesRequest, DownloadSubtitlesResult, MessageBody,
    SubtitleOutputFormatDto, SubtitleTrackDto, TaskCompletionAction, TaskStatusDto, MAIN_QUEUE_ID,
};
use adm_media::subtitles::{
    deduplicate_rolling_cues, normalize_subtitle, parse_subtitle_cues,
    standalone_subtitle_filename, NormalizedSubtitle, SubtitleCue, SubtitleInputFormat,
    SubtitleOutputFormat,
};
use adm_store::{unix_now, StoredTask};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use tracing::warn;
use uuid::Uuid;

use self::companion::{has_distinct_languages, write_bilingual_file};
use super::{infer_name_from_url, DownloadManager, TaskEntry};

pub(crate) fn to_media_output_format(dto: SubtitleOutputFormatDto) -> SubtitleOutputFormat {
    match dto {
        SubtitleOutputFormatDto::Srt => SubtitleOutputFormat::Srt,
        SubtitleOutputFormatDto::Vtt => SubtitleOutputFormat::Vtt,
        SubtitleOutputFormatDto::Raw => SubtitleOutputFormat::Raw,
    }
}

pub(crate) struct FetchedNormalizedTrack {
    pub track: SubtitleTrackDto,
    pub normalized: NormalizedSubtitle,
    pub cues: Vec<SubtitleCue>,
}

impl DownloadManager {
    pub(crate) async fn handle_download_subtitles(
        &self,
        req: DownloadSubtitlesRequest,
    ) -> MessageBody {
        if req.tracks.is_empty() {
            return MessageBody::Error {
                code: "empty_subtitle_tracks".into(),
                message: "at least one Subtitle Track is required".into(),
            };
        }

        let settings = self.settings().await;
        let out_fmt_dto = req
            .output_format
            .unwrap_or(settings.subtitle_preferences.default_output_format);
        let target_fmt = to_media_output_format(out_fmt_dto);
        let save_dir = req
            .save_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&settings.download_dir));
        let _ = std::fs::create_dir_all(&save_dir);

        let category = req
            .category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Documents")
            .to_string();
        let queue_id = req
            .queue_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_QUEUE_ID)
            .to_string();
        let title_stem = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                req.page_url
                    .as_deref()
                    .map(infer_name_from_url)
                    .unwrap_or_else(|| "subtitle".to_string())
            });

        let mut task_ids = Vec::new();
        let mut output_paths = Vec::new();
        let mut fetched_tracks = Vec::new();
        let mut last_error: Option<String> = None;

        for track in &req.tracks {
            match self
                .fetch_and_normalize_subtitle(
                    track,
                    &req.headers,
                    req.proxy_override.as_deref(),
                    target_fmt,
                )
                .await
            {
                Ok(fetched) => {
                    let fname = standalone_subtitle_filename(
                        &title_stem,
                        &track.language,
                        &fetched.normalized.extension,
                    );
                    let out_path = save_dir.join(&fname);
                    match std::fs::write(&out_path, fetched.normalized.content.as_bytes()) {
                        Ok(()) => {
                            let bytes = fetched.normalized.content.len() as u64;
                            let tid = self
                                .record_completed_subtitle_task(
                                    track,
                                    &fname,
                                    &out_path,
                                    &category,
                                    &queue_id,
                                    bytes,
                                    &req.headers,
                                )
                                .await;
                            task_ids.push(tid);
                            output_paths.push(out_path.display().to_string());
                            fetched_tracks.push(fetched);
                        }
                        Err(e) => {
                            last_error = Some(format!("failed to write subtitle {}: {e}", fname));
                        }
                    }
                }
                Err(e) => {
                    warn!(track_id = %track.id, url = %track.url, error = %e, "subtitle fetch failed");
                    last_error = Some(e);
                }
            }
        }

        if task_ids.is_empty() {
            return self
                .fallback_after_direct_subtitle_failure(
                    &req,
                    &title_stem,
                    &save_dir,
                    &category,
                    &queue_id,
                    target_fmt,
                    last_error.unwrap_or_else(|| "failed to download subtitles".into()),
                )
                .await;
        }

        let bilingual_output_path = if req.bilingual_merge
            && fetched_tracks.len() == 2
            && has_distinct_languages(&fetched_tracks[0], &fetched_tracks[1])
        {
            write_bilingual_file(
                &save_dir,
                &title_stem,
                &fetched_tracks[0],
                &fetched_tracks[1],
                target_fmt,
            )
            .ok()
            .map(|p| p.display().to_string())
        } else {
            None
        };

        MessageBody::SubtitlesDownloadResult(DownloadSubtitlesResult {
            task_ids,
            output_paths,
            bilingual_output_path,
            fallback_used: None,
            downsub_url: None,
        })
    }

    pub(crate) async fn fetch_and_normalize_subtitle(
        &self,
        track: &SubtitleTrackDto,
        base_headers: &HashMap<String, String>,
        proxy_override: Option<&str>,
        target_fmt: SubtitleOutputFormat,
    ) -> Result<FetchedNormalizedTrack, String> {
        let raw = self
            .fetch_subtitle_text(track, base_headers, proxy_override)
            .await?;
        let normalized = normalize_subtitle(&raw, track.format_hint.as_deref(), target_fmt)
            .map_err(|e| e.to_string())?;
        let cues = if normalized.preserved_raw {
            parse_subtitle_cues(&raw, normalized.detected_format)
                .map(deduplicate_rolling_cues)
                .unwrap_or_default()
        } else {
            let parse_fmt = match target_fmt {
                SubtitleOutputFormat::Vtt => SubtitleInputFormat::WebVtt,
                _ => SubtitleInputFormat::Srt,
            };
            parse_subtitle_cues(&normalized.content, parse_fmt).unwrap_or_default()
        };
        Ok(FetchedNormalizedTrack {
            track: track.clone(),
            normalized,
            cues,
        })
    }

    async fn fetch_subtitle_text(
        &self,
        track: &SubtitleTrackDto,
        base_headers: &HashMap<String, String>,
        proxy_override: Option<&str>,
    ) -> Result<String, String> {
        let client = if let Some(ov) = proxy_override.filter(|s| !s.trim().is_empty()) {
            let cfg = self.settings().await;
            super::routing::build_client_with_proxy_override(
                ov,
                &cfg.proxy_bypass_list,
                &cfg.default_user_agent,
            )
            .unwrap_or_else(reqwest::Client::new)
        } else {
            self.current_engine().await.client().clone()
        };
        let mut req = client.get(&track.url);
        let mut merged = base_headers.clone();
        for (k, v) in &track.headers {
            merged.insert(k.clone(), v.clone());
        }
        for (k, v) in &merged {
            if !k.trim().is_empty() && !v.is_empty() {
                req = req.header(k.as_str(), v.as_str());
            }
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("subtitle HTTP request failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("subtitle HTTP status {}", status.as_u16()));
        }
        let body = resp
            .text()
            .await
            .map_err(|e| format!("failed to read subtitle body: {e}"))?;
        if body.trim().is_empty() {
            return Err("subtitle response body is empty".into());
        }
        Ok(body)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_completed_subtitle_task(
        &self,
        track: &SubtitleTrackDto,
        filename: &str,
        output_path: &Path,
        category: &str,
        queue_id: &str,
        bytes: u64,
        base_headers: &HashMap<String, String>,
    ) -> String {
        let task_id = Uuid::new_v4().to_string();
        let now = unix_now();
        let queue_order = self.store.next_queue_order(queue_id).unwrap_or(1);
        let mut merged = base_headers.clone();
        for (k, v) in &track.headers {
            merged.insert(k.clone(), v.clone());
        }
        let referer = merged
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
            .map(|(_, v)| v.clone());

        let stored = StoredTask {
            task_id: task_id.clone(),
            url: track.url.clone(),
            filename: filename.to_string(),
            output_path: output_path.display().to_string(),
            category: category.to_string(),
            queue_id: queue_id.to_string(),
            queue_order,
            task_kind: "subtitle".into(),
            status: "completed".into(),
            downloaded_bytes: bytes,
            total_bytes: Some(bytes),
            total_splits: 1,
            max_connections: 1,
            speed_limit_bps: None,
            headers: merged.clone(),
            method: "GET".into(),
            post_body_b64: None,
            referer: referer.clone(),
            description: Some(track.label.clone()),
            expected_checksum: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            media_selection_json: None,
            last_attempt_at: Some(now),
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            completion_action: TaskCompletionAction::None,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            server_etag: None,
            subtitle_attachments_json: None,
            open_publish_draft_on_complete: false,
            created_at: now,
            updated_at: now,
        };
        let _ = self.store.upsert_task(&stored);

        let dto = TaskStatusDto {
            task_id: task_id.clone(),
            url: track.url.clone(),
            filename: filename.to_string(),
            output_path: output_path.display().to_string(),
            category: category.to_string(),
            queue_id: queue_id.to_string(),
            queue_order,
            task_kind: "subtitle".into(),
            downloaded_bytes: bytes,
            total_bytes: Some(bytes),
            speed_bps: 0,
            active_workers: 0,
            total_splits: 1,
            status: "completed".into(),
            speed_limit_bps: None,
            completion_action: TaskCompletionAction::None,
            created_at: now,
            last_attempt_at: Some(now),
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            referer,
            description: Some(track.label.clone()),
            expected_checksum: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            awaiting_address_refresh: false,
            headers: filter_non_sensitive_headers(&merged),
            segments: vec![],
            protocol_label: Some("Subtitle".to_string()),
            probe_summary: None,
            trace_logs: vec![],
        };
        self.tasks.write().await.insert(
            task_id.clone(),
            TaskEntry {
                status: dto.clone(),
                headers: merged,
                method: "GET".into(),
                post_body_b64: None,
                proxy_override: None,
                max_connections: 1,
                explicit_max_connections: None,
                speed_limit_bps: None,
                conflict_policy: None,
                explicit_filename: true,
                remux_backend: adm_media::RemuxBackend::Auto,
                media_selection: None,
                subtitle_attachments: None,
                open_publish_draft_on_complete: false,
                server_last_modified: None,
                server_etag: None,
                next_retry_at: None,
                created_at: now,
                launch_id: 0,
                quota_exempt: Arc::new(AtomicBool::new(false)),
                live_bytes: Arc::new(AtomicU64::new(bytes)),
                control: None,
                media_cancel: None,
                abort_handles: vec![],
            },
        );
        self.broadcast_task_progress(&dto);
        task_id
    }
}
