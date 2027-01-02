//! Guard rails for HLS playlists and downloaded media fragments.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::hls::HlsMediaPlaylist;

use super::MediaPipelineError;

const SNIFF_PREFIX_BYTES: usize = 16 * 1024;

pub fn detect_hls_drm_method(pl: &HlsMediaPlaylist) -> Option<String> {
    for seg in &pl.segments {
        if let Some(k) = &seg.key {
            let kf = k.keyformat.as_deref().unwrap_or("").to_ascii_lowercase();
            if kf.contains("com.apple.streamingkeydelivery") {
                return Some("FairPlay".into());
            }
            if kf.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") {
                return Some("Widevine".into());
            }
            if kf.contains("9a04f079-9840-4286-ab92-e65be0885f95") {
                return Some("PlayReady".into());
            }
            let m = k.method.trim().to_ascii_uppercase();
            if m.starts_with("SAMPLE-AES") || m.contains("FAIRPLAY") || m.contains("WIDEVINE") {
                return Some(k.method.clone());
            }
        }
    }
    None
}

/// Reject a downloaded HLS media segment when its bytes are clearly not audio/video media.
/// Subtitles are text by design and are not content-sniffed.
pub(crate) fn validate_hls_segment(
    prefix: &str,
    index: usize,
    bytes: &[u8],
) -> Result<(), MediaPipelineError> {
    if prefix == "s" || is_supported_media(bytes) {
        return Ok(());
    }
    let role = if prefix == "a" { "audio segment" } else { "video segment" };
    Err(unsupported(role, Some(index + 1), bytes))
}

pub(crate) fn validate_hls_init_section(bytes: &[u8]) -> Result<(), MediaPipelineError> {
    if is_supported_media(bytes) {
        Ok(())
    } else {
        Err(unsupported("initialization section", None, bytes))
    }
}

/// Revalidate a plaintext fragment persisted by an earlier run before trusting the resume fast-path.
pub(crate) fn validate_saved_hls_segment(
    path: &Path,
    prefix: &str,
    index: usize,
) -> Result<(), MediaPipelineError> {
    if prefix == "s" {
        return Ok(());
    }
    validate_hls_segment(prefix, index, &read_prefix(path)?)
}

pub(crate) fn validate_saved_hls_init_section(path: &Path) -> Result<(), MediaPipelineError> {
    validate_hls_init_section(&read_prefix(path)?)
}

fn read_prefix(path: &Path) -> Result<Vec<u8>, MediaPipelineError> {
    let mut bytes = Vec::with_capacity(SNIFF_PREFIX_BYTES);
    File::open(path)?
        .take(SNIFF_PREFIX_BYTES as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn unsupported(role: &str, segment_number: Option<usize>, bytes: &[u8]) -> MediaPipelineError {
    let number = segment_number
        .map(|n| format!(" #{n}"))
        .unwrap_or_default();
    MediaPipelineError::Unsupported(format!(
        "HLS {role}{number} is not audio/video media ({}); the source playlist may contain ads or placeholder files instead of a real video stream",
        describe_payload(bytes)
    ))
}

fn is_supported_media(bytes: &[u8]) -> bool {
    is_mpeg_transport_stream(bytes) || is_iso_bmff(bytes) || is_packed_audio(bytes)
}

fn is_mpeg_transport_stream(bytes: &[u8]) -> bool {
    let Some(bytes) = strip_leading_id3(bytes) else {
        return false;
    };
    if bytes.len() < 188 || bytes[0] != 0x47 {
        return false;
    }
    bytes.iter().step_by(188).take(5).all(|&b| b == 0x47)
}

fn is_iso_bmff(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let size_ok = match size {
        0 => true,
        1 => {
            if bytes.len() < 16 {
                return false;
            }
            let large = u64::from_be_bytes(bytes[8..16].try_into().unwrap());
            large >= 16
        }
        n => n >= 8,
    };
    if !size_ok {
        return false;
    }
    let kind = &bytes[4..8];
    if kind == b"ftyp" && is_still_image_ftyp(bytes) {
        return false;
    }
    [
        b"ftyp", b"styp", b"sidx", b"moof", b"moov", b"mdat", b"emsg", b"prft", b"mfra",
        b"free", b"skip", b"uuid",
    ]
    .iter()
    .any(|known| kind == *known)
}

fn is_still_image_ftyp(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    [
        b"avif", b"avis", b"heic", b"heix", b"heim", b"heis", b"hevm", b"hevs", b"mif1",
        b"msf1",
    ]
    .iter()
    .any(|brand| &bytes[8..12] == *brand)
}

fn is_packed_audio(bytes: &[u8]) -> bool {
    let Some(bytes) = strip_leading_id3(bytes) else {
        return false;
    };
    if bytes.is_empty() {
        return false;
    }
    if bytes.len() >= 7 && bytes[0] == 0xFF && (bytes[1] & 0xF6) == 0xF0 {
        let frame_len = (((bytes[3] & 0x03) as usize) << 11)
            | ((bytes[4] as usize) << 3)
            | ((bytes[5] as usize) >> 5);
        if frame_len >= 7 {
            return true;
        }
    }
    if bytes.len() >= 4
        && bytes[0] == 0xFF
        && (bytes[1] & 0xE0) == 0xE0
        && (bytes[1] >> 1) & 0x03 != 0
        && (bytes[1] >> 3) & 0x03 != 1
        && (bytes[2] >> 4) & 0x0F != 0
        && (bytes[2] >> 4) & 0x0F != 0x0F
        && (bytes[2] >> 2) & 0x03 != 0x03
    {
        return true;
    }
    bytes.starts_with(&[0x0B, 0x77])
        || bytes.starts_with(&[0xAC, 0x40])
        || bytes.starts_with(b"fLaC")
        || bytes.starts_with(b"OggS")
}

/// Return the bytes after one or more leading ID3v2 tags, or `None` for a malformed/truncated tag.
fn strip_leading_id3(mut bytes: &[u8]) -> Option<&[u8]> {
    loop {
        if !bytes.starts_with(b"ID3") {
            return Some(bytes);
        }
        if bytes.len() < 10 || !(2..=4).contains(&bytes[3]) {
            return None;
        }
        let footer = usize::from(bytes[3] == 4 && (bytes[5] & 0x10) != 0) * 10;
        let tag_size_bytes = &bytes[6..10];
        if tag_size_bytes.iter().any(|b| b & 0x80 != 0) {
            return None;
        }
        let tag_size = ((tag_size_bytes[0] as usize) << 21)
            | ((tag_size_bytes[1] as usize) << 14)
            | ((tag_size_bytes[2] as usize) << 7)
            | (tag_size_bytes[3] as usize);
        let total = 10usize.checked_add(tag_size)?.checked_add(footer)?;
        if total > bytes.len() {
            return None;
        }
        bytes = &bytes[total..];
    }
}

fn describe_payload(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "empty response".into();
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return "PNG image".into();
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "JPEG image".into();
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return "GIF image".into();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "WebP image".into();
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && is_still_image_ftyp(bytes) {
        return "HEIF/AVIF image".into();
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return "TIFF image".into();
    }
    if bytes.len() >= 14 && bytes.starts_with(b"BM") {
        return "BMP image".into();
    }
    let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = match without_bom.iter().position(|b| !b.is_ascii_whitespace()) {
        Some(start) => &without_bom[start..],
        None => return "plain text".into(),
    };
    if text.first() == Some(&b'<') {
        let head = String::from_utf8_lossy(&text[..text.len().min(256)]).to_ascii_lowercase();
        if ["<html", "<!doctype html", "<head", "<body"].iter().any(|tag| head.starts_with(tag))
            || head.contains("<html")
        {
            return "HTML document".into();
        }
        if head.starts_with("<?xml") || head.contains("<svg") || head.contains("<rss") {
            return "XML document".into();
        }
        return "markup or text document".into();
    }
    if matches!(text.first(), Some(&b'{') | Some(&b'[')) {
        return "JSON document".into();
    }
    if text.iter().take(512).all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace()) {
        return "plain text".into();
    }
    let hex = bytes[..bytes.len().min(8)]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("unrecognized data starting with {hex}")
}

#[cfg(test)]
#[path = "hls_validation_tests.rs"]
mod tests;
