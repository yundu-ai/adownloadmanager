use adm_media::{convert_ts_to_mp4, parse_boxes};
use std::process::Command;

#[test]
fn pure_rust_ts_to_mp4_produces_ffmpeg_verified_playable_mp4() {
    // Check if ffmpeg is available on this machine to generate a real H.264+AAC TS fixture & validate output.
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("skipping ffmpeg-validated TS->MP4 test: ffmpeg not found in PATH");
        return;
    }

    let tmp_dir = std::env::temp_dir().join(format!("adm_ts2mp4_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let ts_path = tmp_dir.join("input.ts");
    let mp4_path = tmp_dir.join("output_pure_rust.mp4");

    // 1. Generate a genuine H.264 + ADTS AAC MPEG-TS clip using ffmpeg
    let gen_out = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=1.5:size=320x240:rate=30",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1.5:sample_rate=44100",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-f",
            "mpegts",
        ])
        .arg(&ts_path)
        .output()
        .expect("failed to run ffmpeg fixture generator");
    assert!(
        gen_out.status.success(),
        "ffmpeg fixture gen failed: {}",
        String::from_utf8_lossy(&gen_out.stderr)
    );

    // 2. Convert TS -> MP4 using 100% PURE RUST (zero ffmpeg!)
    let ts_bytes = std::fs::read(&ts_path).unwrap();
    let mp4_bytes = convert_ts_to_mp4(&ts_bytes).expect("pure-Rust convert_ts_to_mp4 failed");
    std::fs::write(&mp4_path, &mp4_bytes).unwrap();

    // Verify faststart box layout: ftyp -> moov -> mdat
    let boxes = parse_boxes(&mp4_bytes).unwrap();
    let types: Vec<&[u8; 4]> = boxes.iter().map(|b| &b.box_type).collect();
    assert_eq!(types, vec![b"ftyp", b"moov", b"mdat"]);

    // 3. Validate full decode of both H.264 video & AAC audio streams using ffmpeg!
    let verify = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&mp4_path)
        .args(["-f", "null", "-"])
        .output()
        .expect("failed to run ffmpeg verifier");
    let stderr = String::from_utf8_lossy(&verify.stderr);
    assert!(
        verify.status.success() && stderr.trim().is_empty(),
        "ffmpeg decode verification failed on pure-Rust MP4! status={} stderr={stderr}",
        verify.status
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
