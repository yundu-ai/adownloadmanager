//! Thin helpers around `std::process::Command` that run from the workspace root.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Workspace root (the parent of this crate's manifest directory).
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

/// Resolve a Node-ecosystem binary name; on Windows these are `.cmd` shims.
fn program(name: &str) -> String {
    if cfg!(windows) && matches!(name, "pnpm" | "npm" | "npx") {
        format!("{name}.cmd")
    } else {
        name.to_string()
    }
}

/// Run a command with inherited stdio, failing on a non-zero exit.
pub fn run(name: &str, args: &[&str]) -> Result<(), String> {
    println!("\x1b[2m$ {name} {}\x1b[0m", args.join(" "));
    let status = Command::new(program(name))
        .args(args)
        .current_dir(root())
        .status()
        .map_err(|e| format!("failed to start `{name}`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{name} {}` exited with {status}", args.join(" ")))
    }
}

/// Run a command and capture trimmed stdout, failing on a non-zero exit.
pub fn output(name: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program(name))
        .args(args)
        .current_dir(root())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("failed to start `{name}`: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "`{name} {}` exited with {}",
            args.join(" "),
            out.status
        ))
    }
}

/// Print a section heading.
pub fn step(title: &str) {
    println!("\n\x1b[1;32m==>\x1b[0m \x1b[1m{title}\x1b[0m");
}
