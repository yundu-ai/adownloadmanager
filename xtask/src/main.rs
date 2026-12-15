//! Repository automation, invoked as `cargo xtask <command>` (alias in `.cargo/config.toml`).
//!
//! - `cargo xtask gate`    — run every CI gate locally (Rust, web, extension).
//! - `cargo xtask release` — gate, bump the version, tag, push, and follow the
//!   cross-platform packaging workflow (`.github/workflows/release.yml`) until the
//!   GitHub Release is published.

mod cmd;
mod gate;
mod release;
mod version;

#[cfg(test)]
mod version_tests;

use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  cargo xtask gate [--skip rust,web,extension]
  cargo xtask release <patch|minor|major|X.Y.Z> [options]

Release options:
  --dry-run           Run the gates and print the plan; change nothing
  --skip-gate         Skip the local gates (CI still runs them)
  --skip <list>       Skip some gate groups: rust, web, extension
  --no-watch          Push the tag and return without following the workflow
  --remote <name>     Git remote to push to (default: origin)
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("gate") => gate::Options::parse(&args[1..]).and_then(|opts| gate::run(&opts)),
        Some("release") => release::Options::parse(&args[1..]).and_then(|opts| release::run(&opts)),
        Some("-h" | "--help" | "help") | None => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some(other) => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("\nxtask: error: {err}");
            ExitCode::FAILURE
        }
    }
}
