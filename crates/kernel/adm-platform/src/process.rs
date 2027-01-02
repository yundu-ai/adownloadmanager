use std::process::{Command, Stdio};

use crate::paths::{daemon_stopped_by_user, data_dir, exe_name, is_portable_mode, ENV_DATA_DIR};

fn propagate_portable_env(cmd: &mut Command) {
    if is_portable_mode() {
        cmd.env(ENV_DATA_DIR, data_dir());
    }
}

/// Detach stdio and OS session/window so spawned background processes never inherit a parent TTY
/// (which macOS revokes on terminal close) or a browser Native Messaging stdio pipe.
fn configure_detached_process(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `libc::setsid` is async-signal-safe and detaches the child into its own session.
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc::setsid();
                Ok(())
            });
        }
    }
}

/// Spawn a sibling `adm-daemon` binary in detached background mode (`serve [--port <port>]`).
/// Returns `true` if the sibling binary existed and was spawned.
pub fn spawn_sibling_daemon(port: Option<u16>) -> bool {
    if daemon_stopped_by_user() {
        return false;
    }
    let bin = exe_name("adm-daemon");
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let daemon = dir.join(bin);
    if !daemon.exists() {
        return false;
    }
    let mut cmd = Command::new(daemon);
    propagate_portable_env(&mut cmd);
    cmd.arg("serve");
    if let Some(p) = port {
        cmd.args(["--port", &p.to_string()]);
    }
    configure_detached_process(&mut cmd);
    cmd.spawn().is_ok()
}

/// Spawn a sibling `adm-desktop` binary in detached mode
/// (used when a Download Offer arrives while no desktop GUI is connected).
/// Returns `true` if a sibling binary existed and was spawned.
pub fn spawn_sibling_gui() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let gui = dir.join(exe_name("adm-desktop"));
    if !gui.exists() {
        return false;
    }
    let mut cmd = Command::new(gui);
    propagate_portable_env(&mut cmd);
    configure_detached_process(&mut cmd);
    cmd.spawn().is_ok()
}
