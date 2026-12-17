use super::*;
use crate::ts_demux::{TS_PACKET_SIZE, TS_SYNC_BYTE};

fn args_to_strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn make_ts_pat_pmt(video_st: u8, audio_st: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pat = vec![0xFFu8; TS_PACKET_SIZE];
    pat[0] = TS_SYNC_BYTE;
    pat[1] = 0x40;
    pat[2] = 0x00;
    pat[3] = 0x10;
    pat[4] = 0x00;
    pat[5] = 0x00;
    pat[6] = 0xB0;
    pat[7] = 13;
    pat[8..13].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00]);
    pat[13..17].copy_from_slice(&[0x00, 0x01, 0xE1, 0x00]);
    out.extend_from_slice(&pat);

    let mut pmt = vec![0xFFu8; TS_PACKET_SIZE];
    pmt[0] = TS_SYNC_BYTE;
    pmt[1] = 0x41;
    pmt[2] = 0x00;
    pmt[3] = 0x10;
    pmt[4] = 0x00;
    pmt[5] = 0x02;
    pmt[6] = 0xB0;
    pmt[7] = 23;
    pmt[8..17].copy_from_slice(&[0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x01, 0xF0, 0x00]);
    pmt[17..22].copy_from_slice(&[video_st, 0xE1, 0x01, 0xF0, 0x00]);
    pmt[22..27].copy_from_slice(&[audio_st, 0xE1, 0x02, 0xF0, 0x00]);
    out.extend_from_slice(&pmt);
    out
}

#[test]
fn infer_ffmpeg_container_format_maps_all_video_and_audio_extensions() {
    let cases = [
        ("clip.mkv", "matroska"),
        ("clip.mkv.admpart", "matroska"),
        ("clip.webm", "webm"),
        ("clip.flv", "flv"),
        ("clip.ts", "mpegts"),
        ("clip.m2ts", "mpegts"),
        ("audio.mp3", "mp3"),
        ("audio.mp3.admpart", "mp3"),
        ("audio.ogg", "ogg"),
        ("audio.opus", "opus"),
        ("audio.aac", "adts"),
        ("audio.flac", "flac"),
        ("video.mp4", "mp4"),
        ("video.m4v", "mp4"),
        ("audio.m4a", "mp4"),
        ("no_extension", "mp4"),
    ];
    for (name, expected) in cases {
        assert_eq!(
            infer_ffmpeg_container_format(Path::new(name)),
            expected,
            "mismatch for {name}"
        );
    }
}

#[test]
fn mp4_compatibility_rejects_non_mp4_containers() {
    assert!(is_mp4_compatible_output(Path::new("out.mp4")));
    assert!(is_mp4_compatible_output(Path::new("out.mp4.admpart")));
    assert!(is_mp4_compatible_output(Path::new("out.m4v")));
    assert!(is_mp4_compatible_output(Path::new("out.m4a")));
    assert!(is_mp4_compatible_output(Path::new("out_without_ext")));

    for non_mp4 in [
        "out.mkv",
        "out.mkv.admpart",
        "out.webm",
        "out.flv",
        "out.ts",
        "out.m2ts",
        "out.mp3",
        "out.ogg",
        "out.opus",
        "out.aac",
        "out.flac",
    ] {
        assert!(
            !is_mp4_compatible_output(Path::new(non_mp4)),
            "expected {non_mp4} not to use pure-Rust MP4 path"
        );
    }
}

#[test]
fn build_ffmpeg_args_attaches_aac_adtstoasc_only_for_adts_aac_into_mp4() {
    let inp = Path::new("/tmp/in.ts");

    // TS with ADTS AAC -> MP4: MUST include `-bsf:a aac_adtstoasc` and `-movflags +faststart`.
    let aac_mp4 = args_to_strings(&build_ffmpeg_copy_args(
        &[inp],
        Path::new("/tmp/out.mp4.admpart"),
        true,
        false,
    ));
    assert!(aac_mp4.windows(2).any(|w| w == ["-bsf:a", "aac_adtstoasc"]));
    assert!(aac_mp4.windows(2).any(|w| w == ["-f", "mp4"]));
    assert!(aac_mp4.windows(2).any(|w| w == ["-movflags", "+faststart"]));

    // TS with MP3 (has_adts_aac == false) -> MP4: MUST NOT attach `-bsf:a aac_adtstoasc`.
    let mp3_mp4 = args_to_strings(&build_ffmpeg_copy_args(
        &[inp],
        Path::new("/tmp/out.mp4"),
        false,
        false,
    ));
    assert!(!mp3_mp4.iter().any(|a| a == "aac_adtstoasc"));
    assert!(mp3_mp4.windows(2).any(|w| w == ["-f", "mp4"]));

    // TS with ADTS AAC -> MKV: `-f matroska`, NO `aac_adtstoasc`, NO `+faststart`.
    let aac_mkv = args_to_strings(&build_ffmpeg_copy_args(
        &[inp],
        Path::new("/tmp/out.mkv.admpart"),
        true,
        false,
    ));
    assert!(aac_mkv.windows(2).any(|w| w == ["-f", "matroska"]));
    assert!(!aac_mkv.iter().any(|a| a == "aac_adtstoasc"));
    assert!(!aac_mkv.iter().any(|a| a == "+faststart"));

    // Audio target `.mp3`: `-f mp3`, NO `+faststart`.
    let audio_mp3 = args_to_strings(&build_ffmpeg_copy_args(
        &[inp],
        Path::new("/tmp/track.mp3"),
        false,
        false,
    ));
    assert!(audio_mp3.windows(2).any(|w| w == ["-f", "mp3"]));
    assert!(!audio_mp3.iter().any(|a| a == "+faststart"));
}

#[cfg(unix)]
#[tokio::test]
async fn auto_backend_routes_mkv_and_ts_with_mp3_to_ffmpeg_with_accurate_args() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = std::env::temp_dir().join(format!("adm_remux_route_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // Fake ffmpeg script that records its argv to a sidecar log and creates the output path.
    let log_path = tmp.join("ffmpeg_argv.log");
    let fake_ffmpeg = tmp.join("fake_ffmpeg.sh");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nfor last; do :; done\nprintf 'FAKE_MUXED' > \"$last\"\n",
        log_path.display()
    );
    std::fs::write(&fake_ffmpeg, script).unwrap();
    let mut perms = std::fs::metadata(&fake_ffmpeg).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&fake_ffmpeg, perms).unwrap();

    // Case 1: Valid fMP4 input with `.mkv` output under RemuxBackend::Auto MUST route to FFmpeg `-f matroska`
    // (NOT copy raw fMP4 via native-fmp4-copy!).
    let fmp4_in = tmp.join("input.fmp4");
    let mut fmp4_bytes = vec![0, 0, 0, 16];
    fmp4_bytes.extend_from_slice(b"ftypisom\x00\x00\x00\x01");
    std::fs::write(&fmp4_in, &fmp4_bytes).unwrap();
    let mkv_out = tmp.join("video.mkv.admpart");

    let res = remux_single_stream_with_options(
        &fmp4_in,
        &mkv_out,
        RemuxBackend::Auto,
        Some(&fake_ffmpeg),
        &[],
    )
    .await
    .unwrap();
    assert_eq!(res.backend_used, "ffmpeg-stream-copy");
    let argv = std::fs::read_to_string(&log_path).unwrap();
    assert!(argv.contains("\n-f\nmatroska\n"), "argv was:\n{argv}");
    assert!(!argv.contains("aac_adtstoasc"));

    // Case 2: TS carrying H.264 (0x1B) + MP3 (0x03) -> `.mp4` under Auto MUST route to FFmpeg
    // WITHOUT `-bsf:a aac_adtstoasc` so MP3 audio is preserved intact!
    let ts_mp3_in = tmp.join("h264_mp3.ts");
    std::fs::write(&ts_mp3_in, make_ts_pat_pmt(0x1B, 0x03)).unwrap();
    let mp4_out = tmp.join("out_mp3.mp4.admpart");

    let res2 = remux_single_stream_with_options(
        &ts_mp3_in,
        &mp4_out,
        RemuxBackend::Auto,
        Some(&fake_ffmpeg),
        &[],
    )
    .await
    .unwrap();
    assert_eq!(res2.backend_used, "ffmpeg-stream-copy");
    let argv2 = std::fs::read_to_string(&log_path).unwrap();
    assert!(argv2.contains("\n-f\nmp4\n"), "argv2 was:\n{argv2}");
    assert!(
        !argv2.contains("aac_adtstoasc"),
        "TS-with-MP3 must NOT attach aac_adtstoasc! argv2:\n{argv2}"
    );

    // Case 3: TS carrying H.265 (0x24) + ADTS AAC (0x0F) -> `.mp4` under Auto routes to FFmpeg
    // WITH `-bsf:a aac_adtstoasc`.
    let ts_hevc_aac = tmp.join("hevc_aac.ts");
    std::fs::write(&ts_hevc_aac, make_ts_pat_pmt(0x24, 0x0F)).unwrap();
    let mp4_out2 = tmp.join("out_hevc.mp4");

    let res3 = remux_single_stream_with_options(
        &ts_hevc_aac,
        &mp4_out2,
        RemuxBackend::Auto,
        Some(&fake_ffmpeg),
        &[],
    )
    .await
    .unwrap();
    assert_eq!(res3.backend_used, "ffmpeg-stream-copy");
    let argv3 = std::fs::read_to_string(&log_path).unwrap();
    assert!(
        argv3.contains("-bsf:a\naac_adtstoasc\n"),
        "TS-with-ADTS-AAC must attach aac_adtstoasc! argv3:\n{argv3}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn single_stream_mp4_fast_path_preserves_input_and_overwrites_existing_output() {
    let tmp = std::env::temp_dir().join(format!("adm_remux_fastpath_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let inp = tmp.join("source.mp4");
    let mut payload = vec![0, 0, 0, 16];
    payload.extend_from_slice(b"ftypisom\x00\x00\x00\x01");
    payload.extend_from_slice(&vec![0x5Au8; 4096]);
    std::fs::write(&inp, &payload).unwrap();

    let out = tmp.join("target.mp4.admpart");
    // Pre-populate stale output to verify hard_link_or_copy cleanly replaces it.
    std::fs::write(&out, b"stale").unwrap();

    let res = remux_single_stream_with_options(&inp, &out, RemuxBackend::Auto, None, &[])
        .await
        .unwrap();
    assert_eq!(res.backend_used, "native-fmp4-copy");
    assert_eq!(res.output_bytes, payload.len() as u64);
    assert!(inp.exists(), "input_path must remain intact");
    assert_eq!(std::fs::read(&out).unwrap(), payload);

    // Same-path call must be a safe no-op.
    let res_same = remux_single_stream_with_options(&inp, &inp, RemuxBackend::Auto, None, &[])
        .await
        .unwrap();
    assert_eq!(res_same.backend_used, "native-fmp4-copy");
    assert_eq!(res_same.output_bytes, payload.len() as u64);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
#[ignore]
async fn bench_remux_single_stream_mp4_64mib() {
    use std::io::Write;
    use std::time::Instant;

    let tmp = std::env::temp_dir().join(format!("adm_bench_remux_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let input_path = tmp.join("input_64m.mp4");
    {
        let mut f = std::fs::File::create(&input_path).unwrap();
        let mut header = vec![0u8; 64 * 1024];
        header[0..4].copy_from_slice(&[0, 0, 0, 16]);
        header[4..16].copy_from_slice(b"ftypisom\x00\x00\x00\x01");
        for _ in 0..1024 {
            f.write_all(&header).unwrap();
        }
        f.sync_data().unwrap();
    }

    let mut durations = Vec::new();
    for run in 0..3 {
        let output_path = tmp.join(format!("out_{run}.mp4.admpart"));
        let _ = std::fs::remove_file(&output_path);
        let t0 = Instant::now();
        let res = remux_single_stream_with_options(
            &input_path,
            &output_path,
            RemuxBackend::Auto,
            None,
            &[],
        )
        .await
        .unwrap();
        let elapsed = t0.elapsed();
        assert_eq!(res.output_bytes, 64 * 1024 * 1024);
        assert!(input_path.exists(), "input_path must remain intact");
        println!(
            "[bench_remux_single_mp4 run={run}] 64MiB={:.2}ms backend={}",
            elapsed.as_secs_f64() * 1000.0,
            res.backend_used
        );
        durations.push(elapsed);
        let _ = std::fs::remove_file(&output_path);
    }
    durations.sort();
    println!(
        "[bench_remux_single_mp4 median] 64MiB={:.2}ms",
        durations[1].as_secs_f64() * 1000.0
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
