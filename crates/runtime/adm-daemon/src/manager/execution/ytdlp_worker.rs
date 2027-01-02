use adm_ipc::ExternalToolKindDto;
use adm_media::pipeline::MediaPipelineError;
use adm_media::{MediaDownloadSummary, MediaProgressEvent};
use adm_platform::tools::ToolInvocation;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::broadcast;
use url::Url;

use crate::manager::DownloadManager;

/// Parses a `yt-dlp --newline` progress line (e.g. `[download]  42.3% of ...`) into `0..=100`.
pub(crate) fn parse_ytdlp_percent(line: &str) -> Option<u8> {
    let trimmed = line.trim();
    if !trimmed.starts_with("[download]") {
        return None;
    }
    let pct_pos = trimmed.find('%')?;
    let before = trimmed[..pct_pos].trim();
    let num_str = before.split_whitespace().last()?;
    let pct = num_str.parse::<f64>().ok()?;
    if !pct.is_finite() {
        return None;
    }
    Some(pct.clamp(0.0, 100.0).round() as u8)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_ytdlp_media_download(
    mgr: &DownloadManager,
    page_url: String,
    output_path: PathBuf,
    headers: HashMap<String, String>,
    proxy_override: Option<String>,
    ffmpeg_path: Option<PathBuf>,
    audio_only: bool,
    cancel_flag: Arc<AtomicBool>,
    prog_tx: broadcast::Sender<MediaProgressEvent>,
) -> Result<MediaDownloadSummary, MediaPipelineError> {
    let Some((ytdlp_bin, _)) = mgr.resolve_external_tool(ExternalToolKindDto::YtDlp).await else {
        return Err(MediaPipelineError::Unsupported(
            "yt-dlp is not installed; install it from Settings -> External Tools Center and retry"
                .into(),
        ));
    };

    if let Some(parent) = output_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut args = vec![
        "--no-playlist".to_string(),
        "--newline".to_string(),
        "--no-warnings".to_string(),
        "--force-overwrites".to_string(),
        "-f".to_string(),
        if audio_only {
            "ba[ext=m4a]/ba/b".to_string()
        } else {
            "bv*[ext=mp4][vcodec^=avc1]+ba[ext=m4a]/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b".to_string()
        },
        "--merge-output-format".to_string(),
        if audio_only {
            "m4a".to_string()
        } else {
            "mp4".to_string()
        },
        "-o".to_string(),
        output_path.to_string_lossy().to_string(),
    ];

    let effective_proxy = match proxy_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => Some(p.to_string()),
        None => {
            let cfg = mgr.settings.read().await.clone();
            let proxy_cfg = crate::manager::tasks::routing::proxy_config_from_settings(&cfg);
            let resolved = adm_core::proxy::resolve_proxy(&proxy_cfg);
            Url::parse(&page_url)
                .ok()
                .and_then(|u| adm_core::proxy::select_proxy_for_url(&resolved, &cfg.proxy_bypass_list, &u))
        }
    };
    if let Some(proxy) = effective_proxy {
        args.push("--proxy".to_string());
        args.push(proxy);
    }
    if let Some(ff) = ffmpeg_path {
        args.push("--ffmpeg-location".to_string());
        args.push(ff.to_string_lossy().to_string());
    }
    let _ = headers;
    args.push(page_url);

    let invocation = ToolInvocation {
        program: ytdlp_bin,
        args,
        env: HashMap::new(),
        working_dir: output_path.parent().map(PathBuf::from),
        timeout_ms: 3_600_000,
    };

    let runner = mgr.current_tool_runner();
    let cancel_for_run = cancel_flag.clone();
    let output = tokio::task::spawn_blocking(move || {
        let on_line = |line: &str| {
            if let Some(pct) = parse_ytdlp_percent(line) {
                let mut states = vec![0u8; 100];
                let done = (pct as usize).min(100);
                for st in states.iter_mut().take(done) {
                    *st = 2;
                }
                if done < 100 {
                    states[done] = 1;
                }
                let _ = prog_tx.send(MediaProgressEvent {
                    downloaded_segments: done,
                    total_segments: 100,
                    downloaded_bytes: done as u64,
                    total_bytes_hint: Some(100),
                    completed_segment_bytes: done as u64,
                    speed_bps: 0,
                    active_workers: 1,
                    stage: "downloading (yt-dlp)".into(),
                    is_live_recording: false,
                    recorded_duration_secs: 0,
                    segment_states: states,
                });
            }
        };
        runner.run(&invocation, Some(&cancel_for_run), Some(&on_line))
    })
    .await
    .map_err(|e| MediaPipelineError::Unsupported(format!("yt-dlp task join error: {e}")))?
    .map_err(|e| MediaPipelineError::Unsupported(format!("failed to run yt-dlp: {e}")))?;

    if output.cancelled {
        return Err(MediaPipelineError::Cancelled);
    }
    if output.exit_code != 0 {
        let detail = output
            .stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .or_else(|| output.stdout.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("unknown error");
        return Err(MediaPipelineError::Unsupported(format!(
            "yt-dlp exited with {}: {}",
            output.exit_code,
            detail.trim()
        )));
    }

    let output_bytes = std::fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
    Ok(MediaDownloadSummary {
        protocol: "yt-dlp".into(),
        output_path,
        segments_downloaded: 1,
        remux_backend: "yt-dlp".into(),
        output_bytes,
        skipped: false,
        is_live_recording: false,
        recorded_duration_secs: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_ytdlp_percent;

    #[test]
    fn parses_ytdlp_download_percentage_lines() {
        assert_eq!(
            parse_ytdlp_percent("[download]  42.6% of   18.40MiB at  2.10MiB/s ETA 00:05"),
            Some(43)
        );
        assert_eq!(parse_ytdlp_percent("[download] 100% of   18.40MiB in 00:08"), Some(100));
        assert_eq!(parse_ytdlp_percent("[Merger] Merging formats into out.mp4"), None);
    }
}
