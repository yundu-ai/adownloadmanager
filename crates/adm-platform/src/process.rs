use std::process::Command;

use crate::paths::{data_dir, exe_name, is_portable_mode, ENV_DATA_DIR};

fn propagate_portable_env(cmd: &mut Command) {
    if is_portable_mode() {
        cmd.env(ENV_DATA_DIR, data_dir());
    }
}

/// Spawn a sibling `adm-daemon` binary in detached background mode (`serve [--port <port>]`).
/// Returns `true` if the sibling binary existed and was spawned.
pub fn spawn_sibling_daemon(port: Option<u16>) -> bool {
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().is_ok()
}

/// Spawn a sibling `adm-desktop` (falling back to legacy `adm-gui`) binary in detached mode
/// (used when a Download Offer arrives while no GUI is connected).
/// Returns `true` if a sibling binary existed and was spawned.
pub fn spawn_sibling_gui() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let Some(gui) = [exe_name("adm-desktop"), exe_name("adm-gui")]
        .into_iter()
        .map(|bin| dir.join(bin))
        .find(|path| path.exists())
    else {
        return false;
    };
    let mut cmd = Command::new(gui);
    propagate_portable_env(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().is_ok()
}
