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
    /// Prefer pure-Rust lossless fMP4/TS muxer; fall back to ffmpeg `-c copy` for HEVC/VP9/AV1/MKV/WebM/subtitles.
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

pub async fn remux_single_stream(
    input_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
) -> Result<RemuxResult, RemuxError> {
    remux_single_stream_with_options(input_path, output_path, backend, None, &[]).await
}

pub async fn remux_single_stream_with_options(
    input_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
    ffmpeg_path: Option<&Path>,
    subtitle_paths: &[&Path],
) -> Result<RemuxResult, RemuxError> {
    let head = read_head(input_path, 512)?;
    let looks_like_mp4 = head.len() >= 8 && &head[4..8] == b"ftyp";
    let looks_like_ts = find_ts_sync(&head).is_some();

    if subtitle_paths.is_empty() {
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
    }

    if backend == RemuxBackend::NativePureRust {
        return Err(RemuxError::Ffmpeg(
            "unsupported input format or subtitle track for NativePureRust backend".into(),
        ));
    }

    let mut inputs = vec![input_path];
    inputs.extend_from_slice(subtitle_paths);
    run_ffmpeg_copy(&inputs, output_path, looks_like_ts, ffmpeg_path, !subtitle_paths.is_empty()).await
}

pub async fn remux_video_audio(
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
) -> Result<RemuxResult, RemuxError> {
    remux_video_audio_with_options(video_path, audio_path, output_path, backend, None, &[]).await
}

pub async fn remux_video_audio_with_options(
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
    backend: RemuxBackend,
    ffmpeg_path: Option<&Path>,
    subtitle_paths: &[&Path],
) -> Result<RemuxResult, RemuxError> {
    let v_head = read_head(video_path, 16)?;
    let a_head = read_head(audio_path, 16)?;
    let both_mp4 = v_head.len() >= 8
        && &v_head[4..8] == b"ftyp"
        && a_head.len() >= 8
        && &a_head[4..8] == b"ftyp";

    if both_mp4
        && subtitle_paths.is_empty()
        && matches!(backend, RemuxBackend::Auto | RemuxBackend::NativePureRust)
    {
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

    if backend == RemuxBackend::NativePureRust {
        return Err(RemuxError::Ffmpeg(
            "unsupported tracks for NativePureRust backend".into(),
        ));
    }

    let mut inputs = vec![video_path, audio_path];
    inputs.extend_from_slice(subtitle_paths);
    run_ffmpeg_copy(&inputs, output_path, false, ffmpeg_path, !subtitle_paths.is_empty()).await
}

async fn run_ffmpeg_copy(
    inputs: &[&Path],
    output_path: &Path,
    is_ts_input: bool,
    ffmpeg_path: Option<&Path>,
    has_subtitles: bool,
) -> Result<RemuxResult, RemuxError> {
    let bin = ffmpeg_path.unwrap_or_else(|| Path::new("ffmpeg"));
    let mut cmd = Command::new(bin);
    cmd.arg("-y").arg("-loglevel").arg("error");
    for inp in inputs {
        cmd.arg("-i").arg(inp);
    }
    for idx in 0..inputs.len() {
        cmd.arg("-map").arg(idx.to_string());
    }
    let container_fmt = infer_ffmpeg_container_format(output_path);
    cmd.arg("-c:v").arg("copy").arg("-c:a").arg("copy");
    if has_subtitles {
        if container_fmt == "mp4" {
            cmd.arg("-c:s").arg("mov_text");
        } else {
            cmd.arg("-c:s").arg("copy");
        }
    }
    if is_ts_input && container_fmt == "mp4" {
        cmd.arg("-bsf:a").arg("aac_adtstoasc");
    }
    cmd.arg("-f").arg(container_fmt);
    if container_fmt == "mp4" {
        cmd.arg("-movflags").arg("+faststart");
    }
    cmd.arg(output_path);

    let out = cmd.output().await.map_err(|e| {
        RemuxError::Ffmpeg(format!(
            "failed to spawn ffmpeg ({}): {e}",
            bin.display()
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

/// Infer FFmpeg `-f` container muxer name from output path (stripping trailing `.admpart`).
fn infer_ffmpeg_container_format(output_path: &Path) -> &'static str {
    let raw = output_path.to_string_lossy();
    let base = raw.strip_suffix(".admpart").unwrap_or(&raw);
    let ext = Path::new(base)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mkv" => "matroska",
        "webm" => "webm",
        "flv" => "flv",
        "ts" | "m2ts" => "mpegts",
        "m4a" | "mp4" | "m4v" => "mp4",
        _ => "mp4",
    }
}

fn read_head(path: &Path, n: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; n];
    let read = f.read(&mut buf)?;
    buf.truncate(read);
    Ok(buf)
}
