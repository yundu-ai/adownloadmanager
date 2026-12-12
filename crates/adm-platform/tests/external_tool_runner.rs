use adm_platform::tools::{
    managed_tool_binary_path, platform_tool_limitation, resolve_tool_binary, ExternalToolRunner,
    FakeExternalToolRunner, FakeToolResponse, RealExternalToolRunner, ToolInvocation,
    ToolPathSource,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[test]
fn real_runner_executes_without_shell_injects_env_and_streams_lines() {
    let runner = RealExternalToolRunner;
    let streamed = Arc::new(Mutex::new(Vec::<String>::new()));
    let s_clone = streamed.clone();

    #[cfg(unix)]
    let inv = ToolInvocation {
        program: PathBuf::from("/usr/bin/env"),
        args: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s\\n%s\\n' \"$ADM_ISOLATED_TEST\" \"$1\"".into(),
            "adm_test".into(),
            "safe;echo_not_executed".into(),
        ],
        env: HashMap::from([("ADM_ISOLATED_TEST".into(), "isolated_value".into())]),
        working_dir: None,
        timeout_ms: 5_000,
    };
    #[cfg(windows)]
    let inv = ToolInvocation {
        program: PathBuf::from("cmd"),
        args: vec!["/C".into(), "echo %ADM_ISOLATED_TEST%".into()],
        env: HashMap::from([("ADM_ISOLATED_TEST".into(), "isolated_value".into())]),
        working_dir: None,
        timeout_ms: 5_000,
    };

    let cb = move |line: &str| {
        s_clone.lock().unwrap().push(line.to_string());
    };
    let out = runner.run(&inv, None, Some(&cb)).unwrap();
    assert_eq!(out.exit_code, 0);
    assert!(!out.timed_out);
    assert!(!out.cancelled);
    assert!(out.stdout.contains("isolated_value"));
    #[cfg(unix)]
    assert!(out.stdout.contains("safe;echo_not_executed"));
    assert!(!streamed.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn real_runner_enforces_timeout_and_cancel_signal() {
    let runner = RealExternalToolRunner;
    let timed = runner
        .run(
            &ToolInvocation {
                program: PathBuf::from("sleep"),
                args: vec!["5".into()],
                env: HashMap::new(),
                working_dir: None,
                timeout_ms: 120,
            },
            None,
            None,
        )
        .unwrap();
    assert!(timed.timed_out);

    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        c2.store(true, Ordering::SeqCst);
    });
    let cancelled = runner
        .run(
            &ToolInvocation {
                program: PathBuf::from("sleep"),
                args: vec!["5".into()],
                env: HashMap::new(),
                working_dir: None,
                timeout_ms: 5_000,
            },
            Some(&cancel),
            None,
        )
        .unwrap();
    assert!(cancelled.cancelled);
}

#[test]
fn resolves_tool_precedence_and_detects_linux_arm64_douyin_limitation() {
    let root = std::env::temp_dir().join(format!("adm_tools_res_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data_dir = root.join("portable_data");
    let custom_bin = root.join("custom").join("biliup");
    let managed_bin = managed_tool_binary_path(&data_dir, "biliup");
    let sys_dir = root.join("sysbin");
    let sys_bin = sys_dir.join(adm_platform::exe_name("biliup"));

    for p in [&custom_bin, &managed_bin, &sys_bin] {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"bin").unwrap();
    }

    let (p1, src1) = resolve_tool_binary(
        "biliup",
        Some(custom_bin.to_str().unwrap()),
        &data_dir,
        Some(sys_dir.as_os_str()),
    )
    .unwrap();
    assert_eq!(p1, custom_bin);
    assert_eq!(src1, ToolPathSource::Custom);

    let (p2, src2) =
        resolve_tool_binary("biliup", None, &data_dir, Some(sys_dir.as_os_str())).unwrap();
    assert_eq!(p2, managed_bin);
    assert_eq!(src2, ToolPathSource::Managed);

    std::fs::remove_file(&managed_bin).unwrap();
    let (p3, src3) =
        resolve_tool_binary("biliup", None, &data_dir, Some(sys_dir.as_os_str())).unwrap();
    assert_eq!(p3, sys_bin);
    assert_eq!(src3, ToolPathSource::SystemPath);

    assert!(platform_tool_limitation("douyin_open_cli", "linux", "aarch64").is_some());
    assert!(platform_tool_limitation("douyin_open_cli", "macos", "aarch64").is_none());
    assert!(platform_tool_limitation("biliup", "linux", "aarch64").is_none());

    let fake = FakeExternalToolRunner::new();
    fake.enqueue_response(
        "biliup",
        FakeToolResponse {
            exit_code: 0,
            stdout_lines: vec!["biliup 1.3.8".into()],
            stderr_lines: vec![],
            timed_out: false,
            cancelled: false,
        },
    );
    let out = fake
        .run(
            &ToolInvocation {
                program: PathBuf::from("biliup"),
                args: vec!["--version".into()],
                env: HashMap::new(),
                working_dir: None,
                timeout_ms: 1000,
            },
            None,
            None,
        )
        .unwrap();
    assert_eq!(out.stdout.trim(), "biliup 1.3.8");
    assert_eq!(fake.recorded_invocations().len(), 1);

    let _ = std::fs::remove_dir_all(&root);
}
