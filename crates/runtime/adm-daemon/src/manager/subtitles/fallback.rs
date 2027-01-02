use adm_ipc::{
    DownSubSessionDto, DownloadSubtitlesRequest, DownloadSubtitlesResult, Envelope,
    ExternalToolKindDto, FetchSubtitlesFromUrlRequest, MessageBody, OpenDownSubRequest,
    SubtitleProtocolKind, SubtitleSourceKind, SubtitleTrackDto, MAIN_QUEUE_ID,
};
use adm_media::subtitles::{
    deduplicate_rolling_cues, normalize_subtitle, parse_subtitle_cues,
    standalone_subtitle_filename, SubtitleInputFormat, SubtitleOutputFormat,
};
use adm_platform::tools::ToolInvocation;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use uuid::Uuid;

use super::companion::write_bilingual_file;
use super::{to_media_output_format, FetchedNormalizedTrack};
use crate::manager::{infer_name_from_url, DownloadManager};

pub const DOWNSUB_SESSION_TTL_SECS: u64 = 15 * 60;

pub fn build_downsub_url(page_url: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(page_url.as_bytes()).collect();
    format!("https://downsub.com/?url={encoded}")
}

impl DownloadManager {
    pub(crate) async fn try_cli_subtitle_fallback(
        &self,
        page_url: &str,
        languages: &[String],
        title_stem: &str,
        save_dir: &Path,
        category: &str,
        queue_id: &str,
        target_fmt: SubtitleOutputFormat,
        bilingual_merge: bool,
    ) -> Result<DownloadSubtitlesResult, String> {
        let settings = self.settings().await;
        if !settings.subtitle_preferences.enable_cli_fallback {
            return Err("local CLI subtitle fallback disabled in settings".into());
        }
        let cleaned_url = page_url.trim();
        if cleaned_url.is_empty() {
            return Err("page URL required for CLI subtitle fallback".into());
        }

        let provider_resp = self.probe_subtitle_provider(cleaned_url, languages, None);
        let preferred_provider = provider_resp
            .as_ref()
            .and_then(|(_, r)| r.provider_name.clone());

        let (tool_used, fetched_tracks) = if let Some((_, resp)) =
            provider_resp.filter(|(_, r)| !r.tracks.is_empty())
        {
            let parsed_tracks: Vec<FetchedNormalizedTrack> = resp
                .tracks
                .into_iter()
                .filter_map(|item| {
                    let input_fmt = match item.format.to_ascii_lowercase().as_str() {
                        "vtt" | "webvtt" => SubtitleInputFormat::WebVtt,
                        "ass" | "ssa" => SubtitleInputFormat::Ass,
                        "json3" => SubtitleInputFormat::YoutubeJson3,
                        "bcc" => SubtitleInputFormat::BilibiliBcc,
                        _ => SubtitleInputFormat::Srt,
                    };
                    let fmt_hint = (!item.format.is_empty()).then(|| item.format.as_str());
                    let normalized = normalize_subtitle(&item.content, fmt_hint, target_fmt).ok()?;
                    let cues = parse_subtitle_cues(&item.content, input_fmt).map(deduplicate_rolling_cues).unwrap_or_default();
                    let url = item.source_url.unwrap_or_else(|| cleaned_url.to_string());
                    let track = SubtitleTrackDto {
                        id: Uuid::new_v4().to_string(),
                        url,
                        language: item.language,
                        label: item.label,
                        source_kind: SubtitleSourceKind::Generic,
                        format_hint: fmt_hint.map(str::to_string),
                        protocol: SubtitleProtocolKind::Generic,
                        ..Default::default()
                    };
                    Some(FetchedNormalizedTrack { track, normalized, cues })
                })
                .collect();
            ("plugin_subtitle", parsed_tracks)
        } else if preferred_provider.as_deref() == Some("bilibili_cli") {
            match self
                .fetch_subtitles_via_bilibili_cli(cleaned_url, languages, target_fmt)
                .await
            {
                Ok(tracks) => ("bilibili_cli", tracks),
                Err(bili_err) => {
                    warn!(error = %bili_err, "bilibili-cli subtitle fallback failed, trying yt-dlp");
                    let tracks = self
                        .fetch_subtitles_via_yt_dlp(cleaned_url, languages, target_fmt)
                        .await?;
                    ("yt_dlp", tracks)
                }
            }
        } else {
            let tracks = self
                .fetch_subtitles_via_yt_dlp(cleaned_url, languages, target_fmt)
                .await?;
            ("yt_dlp", tracks)
        };

        let _ = std::fs::create_dir_all(save_dir);
        let mut task_ids = Vec::new();
        let mut output_paths = Vec::new();
        for item in &fetched_tracks {
            let fname = standalone_subtitle_filename(
                title_stem,
                &item.track.language,
                &item.normalized.extension,
            );
            let out_path = save_dir.join(&fname);
            std::fs::write(&out_path, item.normalized.content.as_bytes())
                .map_err(|e| format!("failed to write fallback subtitle: {e}"))?;
            let bytes = item.normalized.content.len() as u64;
            let tid = self
                .record_completed_subtitle_task(
                    &item.track,
                    &fname,
                    &out_path,
                    category,
                    queue_id,
                    bytes,
                    &HashMap::new(),
                )
                .await;
            task_ids.push(tid);
            output_paths.push(out_path.display().to_string());
        }

        let bilingual_output_path = if bilingual_merge && fetched_tracks.len() == 2 {
            write_bilingual_file(
                save_dir,
                title_stem,
                &fetched_tracks[0],
                &fetched_tracks[1],
                target_fmt,
            )
            .ok()
            .map(|p| p.display().to_string())
        } else {
            None
        };

        info!(tool = tool_used, count = task_ids.len(), "subtitle CLI fallback succeeded");
        Ok(DownloadSubtitlesResult {
            task_ids,
            output_paths,
            bilingual_output_path,
            fallback_used: Some(tool_used.to_string()),
            downsub_url: None,
        })
    }

    pub(crate) async fn handle_fetch_subtitles_from_url(
        &self,
        req: FetchSubtitlesFromUrlRequest,
    ) -> MessageBody {
        let page_url = req.page_url.trim().to_string();
        if page_url.is_empty() {
            return MessageBody::Error {
                code: "invalid_page_url".into(),
                message: "page_url cannot be empty".into(),
            };
        }
        let settings = self.settings().await;
        let out_fmt = to_media_output_format(
            req.output_format
                .unwrap_or(settings.subtitle_preferences.default_output_format),
        );
        let save_dir = req
            .save_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&settings.download_dir));
        let title_stem = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| infer_name_from_url(&page_url));
        let langs = if req.languages.is_empty() {
            settings
                .subtitle_preferences
                .preferred_translate_languages
                .iter()
                .take(1)
                .cloned()
                .collect()
        } else {
            req.languages
        };

        match self
            .try_cli_subtitle_fallback(
                &page_url,
                &langs,
                &title_stem,
                &save_dir,
                "Documents",
                MAIN_QUEUE_ID,
                out_fmt,
                req.bilingual_merge,
            )
            .await
        {
            Ok(res) => MessageBody::SubtitlesDownloadResult(res),
            Err(err) => {
                warn!(url = %page_url, error = %err, "CLI subtitle fallback unavailable; returning DownSub URL");
                MessageBody::SubtitlesDownloadResult(DownloadSubtitlesResult {
                    task_ids: Vec::new(),
                    output_paths: Vec::new(),
                    bilingual_output_path: None,
                    fallback_used: Some("downsub".into()),
                    downsub_url: Some(build_downsub_url(&page_url)),
                })
            }
        }
    }

    pub(crate) async fn handle_open_downsub_fallback(
        &self,
        req: OpenDownSubRequest,
    ) -> MessageBody {
        let page_url = req.page_url.trim().to_string();
        if page_url.is_empty() {
            return MessageBody::Error {
                code: "invalid_page_url".into(),
                message: "page_url cannot be empty".into(),
            };
        }
        let downsub_url = build_downsub_url(&page_url);
        if let Err(e) = self.platform.open_url(&downsub_url) {
            warn!(error = %e, "failed to open DownSub URL in browser");
        }
        let dto = DownSubSessionDto {
            downsub_url,
            page_url,
            page_title: req.page_title,
            save_dir: req.save_dir,
            ttl_secs: DOWNSUB_SESSION_TTL_SECS,
        };
        let event = MessageBody::DownSubSessionStarted(dto);
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), event.clone()));
        event
    }

    pub(crate) async fn fallback_after_direct_subtitle_failure(
        &self,
        req: &DownloadSubtitlesRequest,
        title_stem: &str,
        save_dir: &Path,
        category: &str,
        queue_id: &str,
        target_fmt: SubtitleOutputFormat,
        direct_error: String,
    ) -> MessageBody {
        let page_url = req
            .page_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| req.tracks.first().map(|t| t.url.as_str()))
            .unwrap_or("");
        let langs: Vec<String> = req
            .tracks
            .iter()
            .map(|t| t.target_language.clone().unwrap_or_else(|| t.language.clone()))
            .filter(|l| !l.trim().is_empty())
            .collect();

        if !page_url.is_empty() {
            if let Ok(res) = self
                .try_cli_subtitle_fallback(
                    page_url,
                    &langs,
                    title_stem,
                    save_dir,
                    category,
                    queue_id,
                    target_fmt,
                    req.bilingual_merge,
                )
                .await
            {
                return MessageBody::SubtitlesDownloadResult(res);
            }
            return MessageBody::SubtitlesDownloadResult(DownloadSubtitlesResult {
                task_ids: Vec::new(),
                output_paths: Vec::new(),
                bilingual_output_path: None,
                fallback_used: Some("downsub".into()),
                downsub_url: Some(build_downsub_url(page_url)),
            });
        }

        MessageBody::Error {
            code: "subtitle_download_failed".into(),
            message: direct_error,
        }
    }

    async fn fetch_subtitles_via_bilibili_cli(
        &self,
        page_url: &str,
        languages: &[String],
        target_fmt: SubtitleOutputFormat,
    ) -> Result<Vec<FetchedNormalizedTrack>, String> {
        let (bin, _) = self
            .resolve_external_tool(ExternalToolKindDto::BilibiliCli)
            .await
            .ok_or_else(|| "bilibili-cli is not installed".to_string())?;
        let env = self.resolve_authenticated_bili_cli_env();
        let runner = self.current_tool_runner();
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "video".into(),
                page_url.to_string(),
                "-st".into(),
                "--subtitle-format".into(),
                "srt".into(),
            ],
            env,
            working_dir: None,
            timeout_ms: 30_000,
        };
        let out = tokio::task::spawn_blocking(move || runner.run(&inv, None, None))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if out.exit_code != 0 || out.stdout.trim().is_empty() {
            return Err(format!(
                "bilibili-cli exited {} ({})",
                out.exit_code,
                crate::manager::publish::redact_cli_output(out.stderr.trim())
            ));
        }

        let norm = normalize_subtitle(&out.stdout, Some("srt"), target_fmt)
            .map_err(|e| e.to_string())?;
        let cues = parse_subtitle_cues(&out.stdout, SubtitleInputFormat::Srt)
            .map(deduplicate_rolling_cues)
            .unwrap_or_default();
        let lang = languages
            .first()
            .cloned()
            .unwrap_or_else(|| "zh-Hans".into());
        Ok(vec![FetchedNormalizedTrack {
            track: SubtitleTrackDto {
                id: format!("bili_cli_{lang}"),
                url: page_url.to_string(),
                language: lang.clone(),
                label: format!("Bilibili CLI ({lang})"),
                source_kind: SubtitleSourceKind::Generic,
                format_hint: Some("srt".into()),
                protocol: SubtitleProtocolKind::BilibiliBcc,
                ..Default::default()
            },
            normalized: norm,
            cues,
        }])
    }

    fn resolve_authenticated_bili_cli_env(&self) -> HashMap<String, String> {
        let accounts = self.list_publish_accounts();
        let chosen = accounts
            .iter()
            .find(|a| {
                a.platform == adm_ipc::PublishPlatform::Bilibili
                    && a.bili_cli_auth_status == adm_ipc::AuthStatus::Authenticated
                    && a.is_default
            })
            .or_else(|| {
                accounts.iter().find(|a| {
                    a.platform == adm_ipc::PublishPlatform::Bilibili
                        && a.bili_cli_auth_status == adm_ipc::AuthStatus::Authenticated
                })
            });
        if let Some(acc) = chosen {
            let data_dir = self.current_data_dir();
            if let Ok(acc_dir) = crate::manager::publish::ensure_account_dir(&data_dir, acc) {
                return crate::manager::publish::auth_bilibili::bili_cli_isolated_env(&acc_dir);
            }
        }
        HashMap::new()
    }

    async fn fetch_subtitles_via_yt_dlp(
        &self,
        page_url: &str,
        languages: &[String],
        target_fmt: SubtitleOutputFormat,
    ) -> Result<Vec<FetchedNormalizedTrack>, String> {
        let (bin, _) = self
            .resolve_external_tool(ExternalToolKindDto::YtDlp)
            .await
            .ok_or_else(|| "yt-dlp is not installed".to_string())?;
        let work_dir = std::env::temp_dir().join(format!("adm_ytdlp_sub_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
        let out_tpl = work_dir.join("sub.%(ext)s");
        let lang_spec = if languages.is_empty() {
            "zh-Hans,en".to_string()
        } else {
            languages.join(",")
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec![
                "--skip-download".into(),
                "--write-subs".into(),
                "--write-auto-subs".into(),
                "--sub-langs".into(),
                lang_spec,
                "--sub-format".into(),
                "vtt/srt/json3/best".into(),
                "-o".into(),
                out_tpl.display().to_string(),
                page_url.to_string(),
            ],
            env: HashMap::new(),
            working_dir: Some(work_dir.clone()),
            timeout_ms: 45_000,
        };
        let runner = self.current_tool_runner();
        let out = tokio::task::spawn_blocking(move || runner.run(&inv, None, None))
            .await
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&work_dir);
                e.to_string()
            })?
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&work_dir);
                e.to_string()
            })?;

        if out.exit_code != 0 {
            let _ = std::fs::remove_dir_all(&work_dir);
            return Err(format!(
                "yt-dlp exited {} ({})",
                out.exit_code,
                crate::manager::publish::redact_cli_output(out.stderr.trim())
            ));
        }

        let mut results = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&work_dir) {
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !matches!(ext.as_str(), "vtt" | "srt" | "json3" | "ass" | "ttml") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&p) else {
                    continue;
                };
                let Ok(norm) = normalize_subtitle(&raw, Some(&ext), target_fmt) else {
                    continue;
                };
                let cues = parse_subtitle_cues(&raw, norm.detected_format)
                    .map(deduplicate_rolling_cues)
                    .unwrap_or_default();
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("sub");
                let lang = stem
                    .strip_prefix("sub.")
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| languages.first().map(String::as_str).unwrap_or("und"))
                    .to_string();
                results.push(FetchedNormalizedTrack {
                    track: SubtitleTrackDto {
                        id: format!("ytdlp_{lang}"),
                        url: page_url.to_string(),
                        language: lang.clone(),
                        label: format!("yt-dlp ({lang})"),
                        source_kind: SubtitleSourceKind::Generic,
                        format_hint: Some(ext),
                        protocol: SubtitleProtocolKind::YoutubeTimedtext,
                        ..Default::default()
                    },
                    normalized: norm,
                    cues,
                });
            }
        }
        let _ = std::fs::remove_dir_all(&work_dir);

        if results.is_empty() {
            return Err("yt-dlp did not write any subtitle files".into());
        }
        Ok(results)
    }
}
