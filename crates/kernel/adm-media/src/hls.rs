use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

#[derive(Debug, Error)]
pub enum HlsError {
    #[error("invalid HLS playlist: {0}")]
    Parse(String),
    #[error("invalid URL in playlist: {0}")]
    Url(#[from] url::ParseError),
    #[error("AES-128 decryption failed: {0}")]
    Decrypt(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HlsPlaylist {
    Master(HlsMasterPlaylist),
    Media(HlsMediaPlaylist),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsMasterPlaylist {
    pub variants: Vec<HlsVariant>,
    pub audio_renditions: Vec<HlsMediaRendition>,
    #[serde(default)]
    pub subtitle_renditions: Vec<HlsMediaRendition>,
    #[serde(default)]
    pub session_drm_systems: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsVariant {
    pub url: String,
    pub bandwidth: u64,
    pub resolution: Option<(u32, u32)>,
    #[serde(default)]
    pub frame_rate: Option<String>,
    pub codecs: Option<String>,
    pub audio_group: Option<String>,
    #[serde(default)]
    pub subtitle_group: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsMediaRendition {
    pub group_id: String,
    pub name: String,
    pub language: Option<String>,
    pub url: Option<String>,
    pub default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsMediaPlaylist {
    pub target_duration: f64,
    pub media_sequence: u64,
    pub init_map_url: Option<String>,
    pub is_endlist: bool,
    pub segments: Vec<HlsSegment>,
}

impl HlsMediaPlaylist {
    /// Returns true when the media playlist has no `#EXT-X-ENDLIST` tag (live sliding window).
    pub fn is_live(&self) -> bool {
        !self.is_endlist
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsKey {
    pub method: String,
    pub uri: String,
    pub iv: Option<[u8; 16]>,
    #[serde(default)]
    pub keyformat: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlsSegment {
    pub sequence: u64,
    pub duration: f64,
    pub url: String,
    pub byte_range: Option<(u64, u64)>, // (offset, length)
    pub key: Option<HlsKey>,
}

/// Parse an M3U8 Master or Media playlist, resolving all relative URIs against `base_url`.
pub fn parse_m3u8(content: &str, base_url: &str) -> Result<HlsPlaylist, HlsError> {
    let base = Url::parse(base_url)?;
    let lines: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if !lines.first().is_some_and(|l| l.starts_with("#EXTM3U")) {
        return Err(HlsError::Parse("missing #EXTM3U header".into()));
    }

    let is_master = lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF:"));
    if is_master {
        parse_master(&lines, &base).map(HlsPlaylist::Master)
    } else {
        parse_media(&lines, &base).map(HlsPlaylist::Media)
    }
}

fn parse_master(lines: &[&str], base: &Url) -> Result<HlsMasterPlaylist, HlsError> {
    let mut variants = Vec::new();
    let mut audio_renditions = Vec::new();
    let mut subtitle_renditions = Vec::new();
    let mut session_drm_systems = Vec::new();
    let mut pending_stream_attrs: Option<Vec<(String, String)>> = None;

    for &line in lines {
        if let Some(rest) = line.strip_prefix("#EXT-X-SESSION-KEY:") {
            let attrs = parse_attr_list(rest);
            if let Some(drm) = classify_hls_drm_attrs(&attrs) {
                if !session_drm_systems.contains(&drm) {
                    session_drm_systems.push(drm);
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_attr_list(rest);
            let media_type = attr(&attrs, "TYPE").unwrap_or_default();
            if media_type.eq_ignore_ascii_case("AUDIO")
                || media_type.eq_ignore_ascii_case("SUBTITLES")
            {
                let url = match attr(&attrs, "URI") {
                    Some(u) => Some(base.join(&u)?.to_string()),
                    None => None,
                };
                let rendition = HlsMediaRendition {
                    group_id: attr(&attrs, "GROUP-ID").unwrap_or_default(),
                    name: attr(&attrs, "NAME").unwrap_or_default(),
                    language: attr(&attrs, "LANGUAGE"),
                    url,
                    default: attr(&attrs, "DEFAULT")
                        .map(|v| v.eq_ignore_ascii_case("YES"))
                        .unwrap_or(false),
                };
                if media_type.eq_ignore_ascii_case("AUDIO") {
                    audio_renditions.push(rendition);
                } else {
                    subtitle_renditions.push(rendition);
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pending_stream_attrs = Some(parse_attr_list(rest));
        } else if !line.starts_with('#') {
            if let Some(attrs) = pending_stream_attrs.take() {
                let bandwidth = attr(&attrs, "BANDWIDTH")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let resolution = attr(&attrs, "RESOLUTION").and_then(|r| {
                    let (w, h) = r.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                });
                variants.push(HlsVariant {
                    url: base.join(line)?.to_string(),
                    bandwidth,
                    resolution,
                    frame_rate: attr(&attrs, "FRAME-RATE"),
                    codecs: attr(&attrs, "CODECS"),
                    audio_group: attr(&attrs, "AUDIO"),
                    subtitle_group: attr(&attrs, "SUBTITLES"),
                });
            }
        }
    }

    // Sort highest bandwidth first so index 0 is best quality.
    variants.sort_by(|a, b| b.bandwidth.cmp(&a.bandwidth));
    Ok(HlsMasterPlaylist {
        variants,
        audio_renditions,
        subtitle_renditions,
        session_drm_systems,
    })
}

pub(crate) fn classify_hls_drm_attrs(attrs: &[(String, String)]) -> Option<String> {
    let method = attr(attrs, "METHOD").unwrap_or_default().to_ascii_uppercase();
    let keyformat = attr(attrs, "KEYFORMAT")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if keyformat.contains("com.apple.streamingkeydelivery") {
        Some("FairPlay".into())
    } else if keyformat.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") {
        Some("Widevine".into())
    } else if keyformat.contains("9a04f079-9840-4286-ab92-e65be0885f95") {
        Some("PlayReady".into())
    } else if method.starts_with("SAMPLE-AES") {
        Some(method)
    } else {
        None
    }
}

fn parse_media(lines: &[&str], base: &Url) -> Result<HlsMediaPlaylist, HlsError> {
    let mut target_duration = 0.0;
    let mut media_sequence = 0u64;
    let mut seq = 0u64;
    let mut seq_overflowed = false;
    let mut init_map_url = None;
    let mut is_endlist = false;
    let mut current_key: Option<HlsKey> = None;
    let mut pending_duration: Option<f64> = None;
    let mut pending_byte_range: Option<(u64, u64)> = None;
    let mut last_br_end = 0u64;
    let mut segments = Vec::new();

    for &line in lines {
        if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            target_duration = rest.trim().parse().unwrap_or(0.0);
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            media_sequence = rest.trim().parse().unwrap_or(0);
            seq = media_sequence;
            seq_overflowed = false;
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attr_list(rest);
            if let Some(uri) = attr(&attrs, "URI") {
                init_map_url = Some(base.join(&uri)?.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_attr_list(rest);
            let method = attr(&attrs, "METHOD").unwrap_or_else(|| "NONE".to_string());
            if method.eq_ignore_ascii_case("NONE") {
                current_key = None;
            } else {
                let uri = match attr(&attrs, "URI") {
                    Some(u) => base.join(&u)?.to_string(),
                    None => String::new(),
                };
                let iv = attr(&attrs, "IV").and_then(|s| parse_hex_iv(&s));
                let keyformat = attr(&attrs, "KEYFORMAT");
                current_key = Some(HlsKey {
                    method,
                    uri,
                    iv,
                    keyformat,
                });
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            let (len_s, off_s) = match rest.split_once('@') {
                Some((l, o)) => (l, Some(o)),
                None => (rest, None),
            };
            if let Ok(len) = len_s.trim().parse::<u64>() {
                let off = off_s
                    .and_then(|o| o.trim().parse::<u64>().ok())
                    .unwrap_or(last_br_end);
                let end = off.checked_add(len).ok_or_else(|| {
                    HlsError::Parse(format!("EXT-X-BYTERANGE overflow: {len}@{off}"))
                })?;
                pending_byte_range = Some((off, len));
                last_br_end = end;
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let dur_str = rest.split(',').next().unwrap_or("0").trim();
            pending_duration = Some(dur_str.parse().unwrap_or(0.0));
        } else if line == "#EXT-X-ENDLIST" {
            is_endlist = true;
        } else if !line.starts_with('#') {
            if seq_overflowed {
                return Err(HlsError::Parse("HLS media sequence overflow".into()));
            }
            let duration = pending_duration.take().unwrap_or(0.0);
            let byte_range = pending_byte_range.take();
            segments.push(HlsSegment {
                sequence: seq,
                duration,
                url: base.join(line)?.to_string(),
                byte_range,
                key: current_key.clone(),
            });
            match seq.checked_add(1) {
                Some(next) => seq = next,
                None => seq_overflowed = true,
            }
        }
    }

    Ok(HlsMediaPlaylist {
        target_duration,
        media_sequence,
        init_map_url,
        is_endlist,
        segments,
    })
}

/// Decrypt an HLS AES-128-CBC encrypted segment (RFC 8216 §5.2).
/// If `explicit_iv` is `None`, derives the 16-byte IV from big-endian `media_sequence`.
pub fn decrypt_aes128_cbc(
    ciphertext: &[u8],
    key: &[u8; 16],
    explicit_iv: Option<[u8; 16]>,
    media_sequence: u64,
) -> Result<Vec<u8>, HlsError> {
    let iv = explicit_iv.unwrap_or_else(|| {
        let mut buf = [0u8; 16];
        buf[8..16].copy_from_slice(&media_sequence.to_be_bytes());
        buf
    });
    let mut buf = ciphertext.to_vec();
    let plain = Aes128CbcDec::new(key.into(), &iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| HlsError::Decrypt(format!("{e:?}")))?;
    Ok(plain.to_vec())
}

fn parse_hex_iv(s: &str) -> Option<[u8; 16]> {
    let trimmed = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    let padded = format!("{trimmed:0>32}");
    let bytes = hex::decode(padded).ok()?;
    if bytes.len() != 16 {
        return None;
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(&bytes);
    Some(out)
}

fn parse_attr_list(input: &str) -> Vec<(String, String)> {
    let mut res = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i] == b' ') {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = input[key_start..i].trim().to_string();
        i += 1; // skip '='
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let val_start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let val = input[val_start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            res.push((key, val));
        } else {
            let val_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            let val = input[val_start..i].trim().to_string();
            res.push((key, val));
        }
    }
    res
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};

    #[test]
    fn parses_master_and_media_with_aes128_roundtrip() {
        let master = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aac",NAME="English",DEFAULT=YES,URI="audio/eng.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=1280x720,CODECS="avc1.64001f,mp4a.40.2",AUDIO="aac"
720p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,CODECS="avc1.640028,mp4a.40.2",AUDIO="aac"
1080p/index.m3u8
"#;
        let parsed = parse_m3u8(master, "https://cdn.example.com/video/master.m3u8").unwrap();
        let HlsPlaylist::Master(m) = parsed else {
            panic!("expected master");
        };
        assert_eq!(m.variants.len(), 2);
        assert_eq!(m.variants[0].bandwidth, 5_000_000);
        assert_eq!(
            m.variants[0].url,
            "https://cdn.example.com/video/1080p/index.m3u8"
        );
        assert_eq!(m.audio_renditions.len(), 1);

        let media = r#"#EXTM3U
#EXT-X-TARGETDURATION:6
#EXT-X-MEDIA-SEQUENCE:10
#EXT-X-MAP:URI="init.mp4"
#EXT-X-KEY:METHOD=AES-128,URI="key.bin"
#EXTINF:6.0,
seg10.m4s
#EXTINF:5.5,
seg11.m4s
#EXT-X-ENDLIST
"#;
        let parsed_media =
            parse_m3u8(media, "https://cdn.example.com/video/1080p/index.m3u8").unwrap();
        let HlsPlaylist::Media(pl) = parsed_media else {
            panic!("expected media");
        };
        assert_eq!(pl.segments.len(), 2);
        assert_eq!(pl.segments[0].sequence, 10);
        assert_eq!(
            pl.init_map_url.as_deref(),
            Some("https://cdn.example.com/video/1080p/init.mp4")
        );
        assert_eq!(
            pl.segments[0].key.as_ref().unwrap().uri,
            "https://cdn.example.com/video/1080p/key.bin"
        );

        // Encrypt & decrypt test with sequence-derived IV
        let key = [0x42u8; 16];
        let mut iv = [0u8; 16];
        iv[8..16].copy_from_slice(&10u64.to_be_bytes());
        let plain = b"hello HLS AES-128 segment payload!";
        let mut buf = vec![0u8; plain.len() + 16];
        buf[..plain.len()].copy_from_slice(plain);
        let ct = cbc::Encryptor::<aes::Aes128>::new(&key.into(), &iv.into())
            .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
            .unwrap()
            .to_vec();
        let decrypted = decrypt_aes128_cbc(&ct, &key, None, 10).unwrap();
        assert_eq!(decrypted, plain);
        assert!(!pl.is_live());
    }

    #[test]
    fn detects_live_hls_playlist_without_endlist() {
        let live = r#"#EXTM3U
#EXT-X-VERSION:3
#EXT-X-TARGETDURATION:2
#EXT-X-MEDIA-SEQUENCE:42
#EXTINF:2.0,
live_42.ts
#EXTINF:2.0,
live_43.ts
"#;
        let HlsPlaylist::Media(pl) =
            parse_m3u8(live, "https://live.example.com/ch1/index.m3u8").unwrap()
        else {
            panic!("expected media playlist");
        };
        assert!(!pl.is_endlist);
        assert!(pl.is_live());
        assert_eq!(pl.media_sequence, 42);
        assert_eq!(pl.segments.len(), 2);
        assert_eq!(pl.segments[0].sequence, 42);
        assert_eq!(pl.segments[1].sequence, 43);
    }

    #[test]
    fn rejects_byterange_and_media_sequence_overflow() {
        let br_overflow = "#EXTM3U\n#EXT-X-BYTERANGE:10@18446744073709551610\n#EXTINF:2.0,\na.ts\n";
        assert!(matches!(
            parse_m3u8(br_overflow, "https://example.com/p.m3u8"),
            Err(HlsError::Parse(_))
        ));

        let seq_single = "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:18446744073709551615\n#EXTINF:2.0,\na.ts\n";
        let HlsPlaylist::Media(pl) =
            parse_m3u8(seq_single, "https://example.com/p.m3u8").unwrap()
        else {
            panic!("expected media");
        };
        assert_eq!(pl.segments[0].sequence, u64::MAX);

        let seq_overflow =
            "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:18446744073709551615\n#EXTINF:2.0,\na.ts\n#EXTINF:2.0,\nb.ts\n";
        assert!(matches!(
            parse_m3u8(seq_overflow, "https://example.com/p.m3u8"),
            Err(HlsError::Parse(_))
        ));
    }
}
