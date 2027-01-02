use super::*;

fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
    bytes
}

fn mpeg_ts(packets: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; packets * 188];
    for i in (0..bytes.len()).step_by(188) {
        bytes[i] = 0x47;
    }
    bytes
}

fn id3(payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    let n = payload.len();
    bytes.extend_from_slice(&[
        ((n >> 21) & 0x7F) as u8,
        ((n >> 14) & 0x7F) as u8,
        ((n >> 7) & 0x7F) as u8,
        (n & 0x7F) as u8,
    ]);
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn accepts_mpeg_ts_with_and_without_id3() {
    let ts = mpeg_ts(4);
    assert!(validate_hls_segment("v", 0, &ts).is_ok());

    let mut wrapped = id3(b"com.apple.streaming.transportStreamTimestamp");
    wrapped.extend_from_slice(&ts);
    assert!(validate_hls_segment("v", 3, &wrapped).is_ok());
}

#[test]
fn accepts_iso_bmff_init_media_and_still_rejects_avif() {
    let mut init = vec![0, 0, 0, 20];
    init.extend_from_slice(b"ftypisom\x00\x00\x02\x00isom");
    assert!(validate_hls_init_section(&init).is_ok());

    let mut media = vec![0, 0, 0, 16];
    media.extend_from_slice(b"moof");
    media.extend_from_slice(&[0; 8]);
    assert!(validate_hls_segment("v", 1, &media).is_ok());
    assert!(validate_hls_init_section(&media).is_ok());

    let mut avif = vec![0, 0, 0, 20];
    avif.extend_from_slice(b"ftypavif\x00\x00\x00\x00mif1");
    let err = validate_hls_segment("v", 0, &avif).unwrap_err();
    assert!(err.to_string().contains("HEIF/AVIF image"));
}

#[test]
fn accepts_packed_audio_and_does_not_sniff_subtitles() {
    let adts = [0xFF, 0xF1, 0x50, 0x00, 0x01, 0x00, 0xFC];
    assert!(validate_hls_segment("a", 0, &adts).is_ok());
    let mut framed = id3(b"com.apple.streaming.transportStreamTimestamp");
    framed.extend_from_slice(&adts);
    assert!(validate_hls_segment("a", 2, &framed).is_ok());

    let mp3_header = [0xFF, 0xFB, 0x90, 0x00];
    assert!(validate_hls_segment("a", 0, &mp3_header).is_ok());
    assert!(validate_hls_segment("a", 0, &[0x0B, 0x77, 0x00, 0x00]).is_ok());

    assert!(validate_hls_segment("s", 0, b"WEBVTT\n\n00:00.000 --> 00:01.000\nhello\n").is_ok());
}

#[test]
fn rejects_images_documents_empty_and_unknown_payloads() {
    let cases: &[(&[u8], &str)] = &[
        (&png(), "PNG image"),
        (&[0xFF, 0xD8, 0xFF, 0xE0], "JPEG image"),
        (b"GIF89a....", "GIF image"),
        (b"<!DOCTYPE html><html><body>403 Forbidden</body></html>", "HTML document"),
        (b"<?xml version=\"1.0\"?><svg/>", "XML document"),
        (b"{\"error\":\"denied\"}", "JSON document"),
        (b"not a media segment", "plain text"),
        (b"", "empty response"),
    ];
    for (payload, expected) in cases {
        let err = validate_hls_segment("v", 6, payload).unwrap_err();
        assert!(matches!(&err, MediaPipelineError::Unsupported(_)));
        let message = err.to_string();
        assert!(message.contains("video segment #7"), "{message}");
        assert!(message.contains("not audio/video media"), "{message}");
        assert!(message.contains(expected), "{message}");
    }
    let err = validate_hls_segment("a", 0, &png()).unwrap_err();
    assert!(err.to_string().contains("audio segment #1"));
}

#[test]
fn rejects_truncated_or_malformed_media_headers() {
    assert!(validate_hls_segment("v", 0, &mpeg_ts(1)[..187]).is_err());
    let mut broken_ts = mpeg_ts(4);
    broken_ts[188] = 0;
    assert!(validate_hls_segment("v", 0, &broken_ts).is_err());
    assert!(validate_hls_segment("v", 0, b"ID3\x03\x00\x00\x00\x00\x00\x20").is_err());
    assert!(validate_hls_segment("v", 0, b"ID3").is_err());
}

#[test]
fn saved_fragments_are_revalidated_before_resume() {
    let path = std::env::temp_dir().join(format!("adm-hls-validation-{}.frag", std::process::id()));
    std::fs::write(&path, png()).unwrap();
    assert!(validate_saved_hls_segment(&path, "v", 0).is_err());
    assert!(validate_saved_hls_init_section(&path).is_err());

    let ts = mpeg_ts(4);
    std::fs::write(&path, &ts).unwrap();
    assert!(validate_saved_hls_segment(&path, "v", 0).is_ok());
    assert!(validate_saved_hls_init_section(&path).is_ok());
    let _ = std::fs::remove_file(path);
}
