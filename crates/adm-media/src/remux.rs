use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;
use tokio::process::Command;

use crate::mp4_mux::{mux_fmp4_tracks, Mp4MuxError};
use crate::ts_demux::find_ts_sync;
use crate::ts_to_mp4::{convert_ts_to_mp4, TsToMp4Error};

#[derive(Debug, Error)]
pub enum RemuxError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("native MP4 mux error: {0}")]
    Mp4Mux(#[from] Mp4MuxError),
    #[error("native TS->MP4 remux error: {0}")]
    TsToMp4(#[from] TsToMp4Error),
    #[error("ffmpeg failed: {0}")]
    Ffmpeg(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemuxBackend {
    /// Prefer pure-Rust lossless fMP4 muxer when inputs are fMP4; use ffmpeg `-c copy` for TS/MKV.
    Auto,
    /// Strictly pure-Rust ISO-BMFF muxing (zero external dependencies).
    NativePureRust,
    /// Strictly invoke `ffmpeg -c copy -movflags +faststart`.
    FfmpegCopy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemuxResult {
    pub backend_used: String,
    pub output_bytes: u64,
}

/// Losslessly remux a single stream (e.g., concatenated MPEG-TS -> MP4 or fMP4 -> MP4).
pub async fn remux_single_stream(
    input_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
) -> Result<RemuxResult, RemuxError> {
    let head = read_head(input_path, 512)?;
    let looks_like_mp4 = head.len() >= 8 && &head[4..8] == b"ftyp";
    let looks_like_ts = find_ts_sync(&head).is_some();

    if looks_like_mp4 && matches!(backend, RemuxBackend::Auto | RemuxBackend::NativePureRust) {
        if input_path != output_path {
            std::fs::copy(input_path, output_path)?;
        }
        let len = std::fs::metadata(output_path)?.len();
        return Ok(RemuxResult {
            backend_used: "native-fmp4-copy".to_string(),
            output_bytes: len,
        });
    }

    if looks_like_ts && matches!(backend, RemuxBackend::Auto | RemuxBackend::NativePureRust) {
        let ts_bytes = std::fs::read(input_path)?;
        match convert_ts_to_mp4(&ts_bytes) {
            Ok(mp4_bytes) => {
                std::fs::write(output_path, &mp4_bytes)?;
                return Ok(RemuxResult {
                    backend_used: "native-pure-rust-ts2mp4".to_string(),
                    output_bytes: mp4_bytes.len() as u64,
                });
            }
            Err(e) if backend == RemuxBackend::NativePureRust => return Err(e.into()),
            Err(_) => {
                // Exotic codec (e.g. H.265/MP3) -> fall through to FFmpeg `-c copy`.
            }
        }
    }

    if backend == RemuxBackend::NativePureRust {
        return Err(RemuxError::Ffmpeg(
            "unsupported input format for NativePureRust backend".into(),
        ));
    }

    run_ffmpeg_copy(&[input_path], output_path, true).await
}

/// Losslessly mux separate video + audio tracks (e.g., DASH video+audio or HLS video+audio).
pub async fn remux_video_audio(
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
) -> Result<RemuxResult, RemuxError> {
    let v_head = read_head(video_path, 16)?;
    let a_head = read_head(audio_path, 16)?;
    let both_mp4 = v_head.len() >= 8
        && &v_head[4..8] == b"ftyp"
        && a_head.len() >= 8
        && &a_head[4..8] == b"ftyp";

    if both_mp4 && matches!(backend, RemuxBackend::Auto | RemuxBackend::NativePureRust) {
        let v_bytes = std::fs::read(video_path)?;
        let a_bytes = std::fs::read(audio_path)?;
        match mux_fmp4_tracks(&v_bytes, &a_bytes) {
            Ok(muxed) => {
                std::fs::write(output_path, &muxed)?;
                return Ok(RemuxResult {
                    backend_used: "native-pure-rust-fmp4".to_string(),
                    output_bytes: muxed.len() as u64,
                });
            }
            Err(e) if backend == RemuxBackend::NativePureRust => return Err(e.into()),
            Err(_) => {
                // Non-fragmented MP4 or exotic box layout -> fall through to FFmpeg `-c copy`.
            }
        }
    }

    run_ffmpeg_copy(&[video_path, audio_path], output_path, false).await
}

async fn run_ffmpeg_copy(
    inputs: &[&Path],
    output_path: &Path,
    is_ts_input: bool,
) -> Result<RemuxResult, RemuxError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-y").arg("-loglevel").arg("error");
    for inp in inputs {
        cmd.arg("-i").arg(inp);
    }
    cmd.arg("-c").arg("copy");
    if is_ts_input {
        cmd.arg("-bsf:a").arg("aac_adtstoasc");
    }
    cmd.arg("-movflags").arg("+faststart").arg(output_path);

    let out = cmd.output().await.map_err(|e| {
        RemuxError::Ffmpeg(format!(
            "failed to spawn ffmpeg (is ffmpeg in PATH?): {e}"
        ))
    })?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(RemuxError::Ffmpeg(stderr.trim().to_string()));
    }

    let len = std::fs::metadata(output_path)?.len();
    Ok(RemuxResult {
        backend_used: "ffmpeg-stream-copy".to_string(),
        output_bytes: len,
    })
}

fn read_head(path: &Path, n: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; n];
    let read = f.read(&mut buf)?;
    buf.truncate(read);
    Ok(buf)
}
