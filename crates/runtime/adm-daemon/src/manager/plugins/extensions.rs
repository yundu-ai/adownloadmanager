use adm_ipc::{
    PluginSubtitleFetchRequestDto, PluginSubtitleFetchResponseDto,
    PluginTransferCanHandleRequestDto, PluginTransferCanHandleResponseDto,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::extract_host_from_url;
use crate::manager::DownloadManager;

impl DownloadManager {
    pub(crate) fn probe_transfer_executor(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
    ) -> Option<(String, PluginTransferCanHandleResponseDto)> {
        let host = extract_host_from_url(url);
        let req = PluginTransferCanHandleRequestDto {
            url: url.to_string(),
            host,
            headers: headers.clone(),
        };
        self.plugins.probe_transfer_executor(&req)
    }

    pub(crate) fn is_plugin_managed_transfer(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
    ) -> bool {
        self.probe_transfer_executor(url, headers).is_some()
    }

    pub(crate) fn probe_subtitle_provider(
        &self,
        page_url: &str,
        languages: &[String],
        target_format: Option<&str>,
    ) -> Option<(String, PluginSubtitleFetchResponseDto)> {
        let host = extract_host_from_url(page_url);
        let req = PluginSubtitleFetchRequestDto {
            page_url: page_url.to_string(),
            host,
            languages: languages.to_vec(),
            target_format: target_format.map(str::to_string),
            headers: HashMap::new(),
        };
        self.plugins.fetch_subtitles(&req)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn run_sidecar_media_download(
        &self,
        plugin_id: String,
        task_id: String,
        url: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        proxy: Option<String>,
        audio_only: bool,
        cancel_flag: Arc<std::sync::atomic::AtomicBool>,
        prog_tx: tokio::sync::broadcast::Sender<adm_media::MediaProgressEvent>,
    ) -> Result<adm_media::MediaDownloadSummary, adm_media::pipeline::MediaPipelineError> {
        let plugins = self.plugins.clone();
        let exec_req = adm_ipc::PluginTransferExecuteRequestDto {
            task_id,
            url,
            output_path: output_path.display().to_string(),
            headers,
            proxy,
            format_selector: None,
            audio_only,
            extra: None,
        };
        let out_fallback = output_path.clone();
        let pid_label = plugin_id.clone();
        tokio::task::spawn_blocking(move || {
            plugins.execute_sidecar_transfer(
                &plugin_id,
                &exec_req,
                cancel_flag,
                |p| {
                    let _ = prog_tx.send(adm_media::MediaProgressEvent {
                        downloaded_bytes: p.downloaded_bytes,
                        total_bytes_hint: p.total_bytes,
                        speed_bps: p.speed_bps,
                        active_workers: 1,
                        total_segments: 100,
                        downloaded_segments: p
                            .percent
                            .map(|v| v.clamp(0.0, 100.0) as usize)
                            .unwrap_or(0),
                        completed_segment_bytes: p.downloaded_bytes,
                        stage: if p.stage.is_empty() {
                            "downloading".to_string()
                        } else {
                            p.stage
                        },
                        segment_states: Vec::new(),
                        is_live_recording: false,
                        recorded_duration_secs: 0,
                    });
                },
                30 * 60 * 1_000,
            )
        })
        .await
        .map_err(|e| adm_media::pipeline::MediaPipelineError::Unsupported(e.to_string()))
        .and_then(|inner| {
            inner
                .map(|r| {
                    let final_path = if r.output_path.is_empty() {
                        out_fallback
                    } else {
                        PathBuf::from(r.output_path)
                    };
                    let output_bytes = if r.total_bytes > 0 {
                        r.total_bytes
                    } else {
                        std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0)
                    };
                    adm_media::MediaDownloadSummary {
                        protocol: pid_label.clone(),
                        output_path: final_path,
                        segments_downloaded: 1,
                        remux_backend: pid_label,
                        output_bytes,
                        skipped: false,
                        is_live_recording: false,
                        recorded_duration_secs: 0,
                    }
                })
                .map_err(|e| adm_media::pipeline::MediaPipelineError::Unsupported(e.to_string()))
        })
    }
}
