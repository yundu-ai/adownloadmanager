use super::*;

#[test]
fn cli_accepts_global_data_dir_across_subcommands() {
    let before = Cli::try_parse_from(["adm-daemon", "--data-dir", "/tmp/adm-p", "serve"])
        .expect("global --data-dir before subcommand should parse");
    assert_eq!(before.data_dir, Some(PathBuf::from("/tmp/adm-p")));

    let after_list = Cli::try_parse_from(["adm-daemon", "list", "--data-dir", "/tmp/adm-p2"])
        .expect("global --data-dir after list subcommand should parse");
    assert_eq!(after_list.data_dir, Some(PathBuf::from("/tmp/adm-p2")));

    let after_dl = Cli::try_parse_from([
        "adm-daemon",
        "download",
        "https://example.com/file.zip",
        "--data-dir",
        "/tmp/adm-p3",
    ])
    .expect("global --data-dir after download subcommand should parse");
    assert_eq!(after_dl.data_dir, Some(PathBuf::from("/tmp/adm-p3")));

    let after_diag = Cli::try_parse_from(["adm-daemon", "diagnose", "--data-dir", "/tmp/adm-p4"])
        .expect("global --data-dir after diagnose subcommand should parse");
    assert_eq!(after_diag.data_dir, Some(PathBuf::from("/tmp/adm-p4")));
}

#[test]
fn cli_parses_enhanced_download_media_and_queue_flags() {
    let dl = Cli::try_parse_from([
        "adm-daemon",
        "download",
        "https://example.com/archive.zip",
        "--dir",
        "/tmp/out",
        "--queue",
        "Night Queue",
        "--queued-only",
        "--header",
        "Referer: https://example.com/page",
        "--header",
        "X-Token: abc:123",
        "--exit-on-complete",
    ])
    .unwrap();
    match dl.command {
        Commands::Download {
            dir,
            queue,
            queued_only,
            headers,
            exit_on_complete,
            ..
        } => {
            assert_eq!(dir, Some(PathBuf::from("/tmp/out")));
            assert_eq!(queue.as_deref(), Some("Night Queue"));
            assert!(queued_only);
            assert!(exit_on_complete);
            let parsed = parse_cli_headers(&headers).unwrap();
            assert_eq!(
                parsed.get("Referer").map(String::as_str),
                Some("https://example.com/page")
            );
            assert_eq!(parsed.get("X-Token").map(String::as_str), Some("abc:123"));
        }
        _ => panic!("expected Download command"),
    }

    let media = Cli::try_parse_from([
        "adm-daemon",
        "media",
        "https://example.com/live.m3u8",
        "--dir",
        "/tmp/vid",
        "--queue",
        "main",
        "--queued-only",
        "--header",
        "User-Agent: CustomUA",
        "--exit-on-complete",
    ])
    .unwrap();
    assert!(matches!(
        media.command,
        Commands::Media {
            queued_only: true,
            exit_on_complete: true,
            ..
        }
    ));

    for args in [
        vec!["adm-daemon", "queue", "list"],
        vec!["adm-daemon", "queue", "start", "Night Queue"],
        vec!["adm-daemon", "queue", "stop", "q_night"],
    ] {
        let parsed = Cli::try_parse_from(args).unwrap();
        assert!(matches!(parsed.command, Commands::Queue { .. }));
    }

    assert!(parse_cli_headers(&["MalformedHeader".into()]).is_err());
    assert!(parse_cli_headers(&[": empty-name".into()]).is_err());
}
