use std::process::Command;

use crate::paths::exe_name;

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

/// Spawn a sibling `adm-gui` binary in detached mode (used when a Download Offer arrives while no GUI is connected).
/// Returns `true` if the sibling binary existed and was spawned.
pub fn spawn_sibling_gui() -> bool {
    let bin = exe_name("adm-gui");
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let gui = dir.join(bin);
    if !gui.exists() {
        return false;
    }
    let mut cmd = Command::new(gui);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().is_ok()
}
