use adm_ipc::{
    DownloadVideoWithSubtitlesRequest, MessageBody, SubtitleAttachmentsConfigDto,
    SubtitleDeliveryMode,
};
use adm_media::remux_attach_subtitles_lossless;
use adm_media::subtitles::{
    bilingual_subtitle_filename, format_srt, format_vtt, merge_bilingual_cues,
    sidecar_subtitle_filename, SubtitleOutputFormat,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use uuid::Uuid;

use super::{to_media_output_format, FetchedNormalizedTrack};
use crate::manager::spawn::FileDownloadParams;
use crate::manager::{infer_name_from_url, DownloadManager};

pub(crate) struct CompanionSubtitleOutcome {
    pub updated_video_bytes: Option<u64>,
    pub note: Option<String>,
}

impl DownloadManager {
    pub(crate) async fn handle_download_video_with_subtitles(
        &self,
        req: DownloadVideoWithSubtitlesRequest,
    ) -> MessageBody {
        let explicit_name = req
            .filename
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let has_explicit_filename = explicit_name.is_some();
        let fname = explicit_name.unwrap_or_else(|| infer_name_from_url(&req.url));
        let save_dir_override = req
            .save_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let attachments = (!req.subtitle_attachments.tracks.is_empty())
            .then_some(req.subtitle_attachments);

        let task_id = self
            .spawn_file_download_params(FileDownloadParams {
                url: req.url,
                filename: fname,
                has_explicit_filename,
                headers: req.headers,
                explicit_max_connections: None,
                speed_limit_bps: None,
                conflict_policy: None,
                method: None,
                post_body_b64: None,
                category_override: None,
                save_dir_override,
                queue_id: req.queue_id,
                start_paused: false,
                known_total_bytes: None,
                expected_checksum: None,
                description: None,
                proxy_override: req
                    .proxy_override
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
                completion_action: None,
                prefetch_handoff: None,
                subtitle_attachments: attachments,
            })
            .await;

        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(task_id),
            reason: None,
            offer_id: None,
            pending_confirmation: false,
        }
    }

    pub(crate) async fn maybe_apply_companion_subtitles(
        &self,
        task_id: &str,
        launch_id: u64,
        final_path: &Path,
    ) -> CompanionSubtitleOutcome {
        let sub_ctx = {
            let guard = self.tasks.read().await;
            guard.get(task_id).and_then(|entry| {
                if entry.launch_id == launch_id {
                    entry.subtitle_attachments.clone().map(|att| {
                        (att, entry.headers.clone(), entry.proxy_override.clone())
                    })
                } else {
                    None
                }
            })
        };
        match sub_ctx {
            Some((att, hdrs, proxy_ov)) => {
                self.apply_video_subtitle_attachments(
                    task_id,
                    final_path,
                    &hdrs,
                    proxy_ov.as_deref(),
                    &att,
                )
                .await
            }
            None => CompanionSubtitleOutcome {
                updated_video_bytes: None,
                note: None,
            },
        }
    }

    pub(crate) async fn apply_video_subtitle_attachments(
        &self,
        task_id: &str,
        video_path: &Path,
        base_headers: &HashMap<String, String>,
        proxy_override: Option<&str>,
        attachments: &SubtitleAttachmentsConfigDto,
    ) -> CompanionSubtitleOutcome {
        if attachments.tracks.is_empty() {
            return CompanionSubtitleOutcome {
                updated_video_bytes: None,
                note: None,
            };
        }
        let settings = self.settings().await;
        let out_fmt_dto = attachments
            .output_format
            .unwrap_or(settings.subtitle_preferences.default_output_format);
        let target_fmt = to_media_output_format(out_fmt_dto);

        let mut fetched = Vec::new();
        for track in &attachments.tracks {
            match self
                .fetch_and_normalize_subtitle(track, base_headers, proxy_override, target_fmt)
                .await
            {
                Ok(item) => fetched.push(item),
                Err(e) => {
                    warn!(task_id, track_id = %track.id, error = %e, "companion subtitle download failed");
                }
            }
        }
        if fetched.is_empty() {
            return CompanionSubtitleOutcome {
                updated_video_bytes: None,
                note: Some("subtitles unavailable".into()),
            };
        }

        if attachments.delivery_mode == SubtitleDeliveryMode::SoftEmbed {
            let tmp_dir = video_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!(".adm-sub-embed-{}", Uuid::new_v4()));
            if std::fs::create_dir_all(&tmp_dir).is_ok() {
                let mut tmp_files = Vec::new();
                for (idx, item) in fetched.iter().enumerate() {
                    let (content, ext) = if item.normalized.extension == "json" {
                        (format_srt(&item.cues), "srt")
                    } else {
                        (
                            item.normalized.content.clone(),
                            item.normalized.extension.as_str(),
                        )
                    };
                    if content.trim().is_empty() {
                        continue;
                    }
                    let p = tmp_dir.join(format!("sub_{idx}.{ext}"));
                    if std::fs::write(&p, content.as_bytes()).is_ok() {
                        tmp_files.push(p);
                    }
                }
                if attachments.bilingual_merge
                    && fetched.len() == 2
                    && has_distinct_languages(&fetched[0], &fetched[1])
                {
                    if let Ok(bi_path) = write_bilingual_file(
                        &tmp_dir,
                        "bilingual",
                        &fetched[0],
                        &fetched[1],
                        SubtitleOutputFormat::Srt,
                    ) {
                        tmp_files.push(bi_path);
                    }
                }
                let ffmpeg_path = {
                    let p = settings.ffmpeg_path.trim();
                    (!p.is_empty()).then(|| PathBuf::from(p))
                };
                let refs: Vec<&Path> = tmp_files.iter().map(PathBuf::as_path).collect();
                let res =
                    remux_attach_subtitles_lossless(video_path, &refs, ffmpeg_path.as_deref())
                        .await;
                let _ = std::fs::remove_dir_all(&tmp_dir);
                match res {
                    Ok(remuxed) => {
                        info!(task_id, tracks = refs.len(), "embedded lossless soft subtitles");
                        return CompanionSubtitleOutcome {
                            updated_video_bytes: Some(remuxed.output_bytes),
                            note: Some(format!("embedded {} subtitle(s) via ffmpeg", refs.len())),
                        };
                    }
                    Err(e) => {
                        warn!(task_id, error = %e, "soft_embed failed, falling back to sidecar files");
                        write_sidecars(video_path, &fetched, attachments.bilingual_merge, target_fmt);
                        return CompanionSubtitleOutcome {
                            updated_video_bytes: None,
                            note: Some(format!("soft_embed fallback to sidecar: {e}")),
                        };
                    }
                }
            }
        }

        let written = write_sidecars(video_path, &fetched, attachments.bilingual_merge, target_fmt);
        CompanionSubtitleOutcome {
            updated_video_bytes: None,
            note: Some(format!("saved {written} sidecar subtitle(s)")),
        }
    }
}

fn write_sidecars(
    video_path: &Path,
    fetched: &[FetchedNormalizedTrack],
    bilingual_merge: bool,
    target_fmt: SubtitleOutputFormat,
) -> usize {
    let mut written = 0usize;
    for item in fetched {
        let sidecar =
            sidecar_subtitle_filename(video_path, &item.track.language, &item.normalized.extension);
        if std::fs::write(&sidecar, item.normalized.content.as_bytes()).is_ok() {
            written += 1;
        }
    }
    if bilingual_merge
        && fetched.len() == 2
        && has_distinct_languages(&fetched[0], &fetched[1])
    {
        let dir = video_path.parent().unwrap_or_else(|| Path::new("."));
        let stem = video_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("video");
        if write_bilingual_file(dir, stem, &fetched[0], &fetched[1], target_fmt).is_ok() {
            written += 1;
        }
    }
    written
}

pub(crate) fn has_distinct_languages(
    first: &FetchedNormalizedTrack,
    second: &FetchedNormalizedTrack,
) -> bool {
    let l1 = first.track.language.trim().to_ascii_lowercase();
    let l2 = second.track.language.trim().to_ascii_lowercase();
    !l1.is_empty() && !l2.is_empty() && l1 != l2
}

pub(crate) fn write_bilingual_file(
    dir: &Path,
    base_stem: &str,
    first: &FetchedNormalizedTrack,
    second: &FetchedNormalizedTrack,
    target_fmt: SubtitleOutputFormat,
) -> Result<PathBuf, String> {
    let merged = merge_bilingual_cues(&first.cues, &second.cues);
    if merged.is_empty() {
        return Err("bilingual merge produced empty cues".into());
    }
    let (content, ext) = match target_fmt {
        SubtitleOutputFormat::Vtt => (format_vtt(&merged), "vtt"),
        _ => (format_srt(&merged), "srt"),
    };
    let fname = bilingual_subtitle_filename(
        base_stem,
        &first.track.language,
        &second.track.language,
        ext,
    );
    let path = dir.join(fname);
    std::fs::write(&path, content.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}
