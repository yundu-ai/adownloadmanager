#[cfg(test)]
#[path = "remux_tests.rs"]
mod tests;

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;
use thiserror::Error;
use tokio::process::Command;

use crate::mp4_mux::{mux_fmp4_files, Mp4MuxError};
use crate::ts_demux::{find_ts_sync, inspect_ts_file_stream_types, ElementaryStreamType};
use crate::ts_to_mp4::{convert_ts_file_to_mp4, TsToMp4Error};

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
    /// Prefer pure-Rust lossless fMP4/TS muxer for MP4-compatible targets; fall back to
    /// ffmpeg `-c copy` for MKV/WebM/FLV/audio containers, subtitles, or unsupported codecs.
    Auto,
    /// Strictly pure-Rust ISO-BMFF muxing (zero external dependencies).
    NativePureRust,
    /// Strictly invoke `ffmpeg -c copy`.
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
    let inp_probe = input_path.to_path_buf();
    let (looks_like_mp4, looks_like_ts, ts_stream_types) =
        tokio::task::spawn_blocking(move || -> std::io::Result<_> {
            let head = read_head(&inp_probe, 512)?;
            let looks_like_mp4 = head.len() >= 8 && &head[4..8] == b"ftyp";
            let looks_like_ts = find_ts_sync(&head).is_some();
            let ts_stream_types = if looks_like_ts {
                inspect_ts_file_stream_types(&inp_probe).unwrap_or_default()
            } else {
                Vec::new()
            };
            Ok((looks_like_mp4, looks_like_ts, ts_stream_types))
        })
        .await
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("probe task panicked: {e}")))??;

    let mp4_compatible = is_mp4_compatible_output(output_path);
    let allow_native = subtitle_paths.is_empty()
        && match backend {
            RemuxBackend::NativePureRust => true,
            RemuxBackend::Auto => mp4_compatible,
            RemuxBackend::FfmpegCopy => false,
        };

    if allow_native {
        if looks_like_mp4 {
            let inp = input_path.to_path_buf();
            let out = output_path.to_path_buf();
            let len = tokio::task::spawn_blocking(move || -> std::io::Result<u64> {
                if inp != out {
                    hard_link_or_copy(&inp, &out)?;
                }
                Ok(std::fs::metadata(&out)?.len())
            })
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("copy task panicked: {e}")))??;
            return Ok(RemuxResult {
                backend_used: "native-fmp4-copy".to_string(),
                output_bytes: len,
            });
        }

        if looks_like_ts {
            let has_unsupported_es = backend == RemuxBackend::Auto
                && ts_stream_types.iter().any(|st| {
                    !matches!(
                        st,
                        ElementaryStreamType::H264 | ElementaryStreamType::AacAdts
                    )
                });
            if !has_unsupported_es {
                let inp = input_path.to_path_buf();
                let out = output_path.to_path_buf();
                let conv_res = tokio::task::spawn_blocking(move || {
                    convert_ts_file_to_mp4(&inp, &out)
                })
                .await
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("ts2mp4 task panicked: {e}")))?;
                match conv_res {
                    Ok(output_bytes) => {
                        return Ok(RemuxResult {
                            backend_used: "native-pure-rust-ts2mp4".to_string(),
                            output_bytes,
                        });
                    }
                    Err(e) if backend == RemuxBackend::NativePureRust => return Err(e.into()),
                    Err(_) => {
                        let _ = std::fs::remove_file(output_path);
                    }
                }
            }
        }
    }

    if backend == RemuxBackend::NativePureRust {
        return Err(RemuxError::Ffmpeg(
            "unsupported input format or subtitle track for NativePureRust backend".into(),
        ));
    }

    let has_adts_aac =
        looks_like_ts && ts_stream_types.contains(&ElementaryStreamType::AacAdts);
    let mut inputs = vec![input_path];
    inputs.extend_from_slice(subtitle_paths);
    run_ffmpeg_copy(
        &inputs,
        output_path,
        has_adts_aac,
        ffmpeg_path,
        !subtitle_paths.is_empty(),
    )
    .await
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
    let vp_probe = video_path.to_path_buf();
    let ap_probe = audio_path.to_path_buf();
    let both_mp4 = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
        let v_head = read_head(&vp_probe, 16)?;
        let a_head = read_head(&ap_probe, 16)?;
        Ok(v_head.len() >= 8
            && &v_head[4..8] == b"ftyp"
            && a_head.len() >= 8
            && &a_head[4..8] == b"ftyp")
    })
    .await
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("probe task panicked: {e}")))??;

    let mp4_compatible = is_mp4_compatible_output(output_path);
    let allow_native = both_mp4
        && subtitle_paths.is_empty()
        && match backend {
            RemuxBackend::NativePureRust => true,
            RemuxBackend::Auto => mp4_compatible,
            RemuxBackend::FfmpegCopy => false,
        };

    if allow_native {
        let vp = video_path.to_path_buf();
        let ap = audio_path.to_path_buf();
        let out = output_path.to_path_buf();
        let mux_res = tokio::task::spawn_blocking(move || mux_fmp4_files(&vp, &ap, &out))
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("fmp4 mux task panicked: {e}")))?;
        match mux_res {
            Ok(output_bytes) => {
                return Ok(RemuxResult {
                    backend_used: "native-pure-rust-fmp4".to_string(),
                    output_bytes,
                });
            }
            Err(e) if backend == RemuxBackend::NativePureRust => return Err(e.into()),
            Err(_) => {
                let _ = std::fs::remove_file(output_path);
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
    run_ffmpeg_copy(
        &inputs,
        output_path,
        false,
        ffmpeg_path,
        !subtitle_paths.is_empty(),
    )
    .await
}

/// Losslessly embed one or more normalized subtitle files into an existing video container via
/// FFmpeg `-c:v copy -c:a copy` (zero re-encoding, ADR-0003) and atomically replace `video_path`.
pub async fn remux_attach_subtitles_lossless(
    video_path: &Path,
    subtitle_paths: &[&Path],
    ffmpeg_path: Option<&Path>,
) -> Result<RemuxResult, RemuxError> {
    if subtitle_paths.is_empty() {
        let len = std::fs::metadata(video_path)?.len();
        return Ok(RemuxResult {
            backend_used: "noop-no-subtitles".to_string(),
            output_bytes: len,
        });
    }
    let ext = video_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let tmp_name = format!(".{stem}.admsubs.{ext}");
    let tmp_path = match video_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(tmp_name),
        _ => std::path::PathBuf::from(tmp_name),
    };
    let mut inputs = vec![video_path];
    inputs.extend_from_slice(subtitle_paths);
    let res = run_ffmpeg_copy(&inputs, &tmp_path, false, ffmpeg_path, true).await;
    match res {
        Ok(remuxed) => {
            if let Err(err) = std::fs::rename(&tmp_path, video_path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(RemuxError::Io(err));
            }
            Ok(remuxed)
        }
        Err(err) => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

/// Build the FFmpeg lossless stream-copy argument vector.
///
/// Only attaches `-bsf:a aac_adtstoasc` when `has_adts_aac` is confirmed true (PMT stream_type `0x0F`)
/// AND the target container is MP4, preventing failures on TS streams carrying MP3/AC-3/Opus audio.
pub fn build_ffmpeg_copy_args(
    inputs: &[&Path],
    output_path: &Path,
    has_adts_aac: bool,
    has_subtitles: bool,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(inputs.len() * 4 + 16);
    args.push("-y".into());
    args.push("-loglevel".into());
    args.push("error".into());
    for inp in inputs {
        args.push("-i".into());
        args.push(inp.as_os_str().to_os_string());
    }
    for idx in 0..inputs.len() {
        args.push("-map".into());
        args.push(idx.to_string().into());
    }
    let container_fmt = infer_ffmpeg_container_format(output_path);
    args.push("-c:v".into());
    args.push("copy".into());
    args.push("-c:a".into());
    args.push("copy".into());
    if has_subtitles {
        args.push("-c:s".into());
        if container_fmt == "mp4" {
            args.push("mov_text".into());
        } else {
            args.push("copy".into());
        }
    }
    if has_adts_aac && container_fmt == "mp4" {
        args.push("-bsf:a".into());
        args.push("aac_adtstoasc".into());
    }
    args.push("-f".into());
    args.push(container_fmt.into());
    if container_fmt == "mp4" {
        args.push("-movflags".into());
        args.push("+faststart".into());
    }
    args.push(output_path.as_os_str().to_os_string());
    args
}

async fn run_ffmpeg_copy(
    inputs: &[&Path],
    output_path: &Path,
    has_adts_aac: bool,
    ffmpeg_path: Option<&Path>,
    has_subtitles: bool,
) -> Result<RemuxResult, RemuxError> {
    let bin = ffmpeg_path.unwrap_or_else(|| Path::new("ffmpeg"));
    let args = build_ffmpeg_copy_args(inputs, output_path, has_adts_aac, has_subtitles);
    let mut cmd = Command::new(bin);
    cmd.args(&args);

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

fn normalized_output_extension(output_path: &Path) -> Option<String> {
    let raw = output_path.to_string_lossy();
    let base = raw.strip_suffix(".admpart").unwrap_or(&raw);
    Path::new(base)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
}

/// Returns true only when the output extension is MP4-compatible (`.mp4`, `.m4v`, `.m4a`, or missing).
pub fn is_mp4_compatible_output(output_path: &Path) -> bool {
    match normalized_output_extension(output_path).as_deref() {
        None | Some("mp4" | "m4v" | "m4a") => true,
        Some(_) => false,
    }
}

/// Infer FFmpeg `-f` container muxer name from output path (stripping trailing `.admpart`).
pub fn infer_ffmpeg_container_format(output_path: &Path) -> &'static str {
    match normalized_output_extension(output_path).as_deref() {
        Some("mkv") => "matroska",
        Some("webm") => "webm",
        Some("flv") => "flv",
        Some("ts" | "m2ts") => "mpegts",
        Some("mp3") => "mp3",
        Some("ogg") => "ogg",
        Some("opus") => "opus",
        Some("aac") => "adts",
        Some("flac") => "flac",
        Some("m4a" | "mp4" | "m4v") | None => "mp4",
        Some(_) => "mp4",
    }
}

/// Zero-copy fast path for single-track MP4 delivery: hard-link when source and destination share
/// a filesystem (keeping `src` intact for callers), falling back to `std::fs::copy` across mounts
/// or filesystems without hard-link support.
fn hard_link_or_copy(src: &Path, dst: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(dst);
    if std::fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dst)?;
    Ok(())
}

fn read_head(path: &Path, n: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; n];
    let read = f.read(&mut buf)?;
    buf.truncate(read);
    Ok(buf)
}
