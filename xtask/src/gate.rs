//! Local mirror of the CI gates (`ci-rust.yml`, `ci-web.yml`, `ci-extension.yml`)
//! plus the zero-JIT mobile feature matrix from `.agents/rules/rust-architecture.md`.

use crate::cmd::{run as sh, step};

#[derive(Debug, Default, Clone, Copy)]
pub struct Options {
    pub skip_rust: bool,
    pub skip_web: bool,
    pub skip_extension: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--skip" => {
                    let list = it.next().ok_or("--skip needs a value, e.g. --skip web")?;
                    opts.apply_skip(list)?;
                }
                other => return Err(format!("unknown gate option `{other}`")),
            }
        }
        Ok(opts)
    }

    /// Apply a comma-separated `--skip` list.
    pub fn apply_skip(&mut self, list: &str) -> Result<(), String> {
        for item in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match item {
                "rust" => self.skip_rust = true,
                "web" => self.skip_web = true,
                "extension" => self.skip_extension = true,
                other => {
                    return Err(format!(
                        "unknown gate group `{other}` (expected rust, web, extension)"
                    ));
                }
            }
        }
        Ok(())
    }
}

pub fn run_gates(opts: &Options) -> Result<(), String> {
    if !opts.skip_rust {
        step("Rust gate");
        sh("cargo", &["check", "--workspace", "--locked"])?;
        sh(
            "cargo",
            &[
                "check",
                "-p",
                "adm-plugin",
                "--no-default-features",
                "--locked",
            ],
        )?;
        sh(
            "cargo",
            &[
                "check",
                "-p",
                "adm-daemon",
                "--no-default-features",
                "--locked",
            ],
        )?;
        sh("cargo", &["test", "--workspace", "--locked"])?;
    }
    if !opts.skip_web {
        step("Web gate");
        sh("pnpm", &["install", "--frozen-lockfile"])?;
        sh("pnpm", &["run", "schemas:check"])?;
        sh("pnpm", &["run", "styles:check"])?;
        sh("pnpm", &["run", "lint"])?;
        sh("pnpm", &["run", "fmt:check"])?;
        sh("pnpm", &["run", "build"])?;
        sh("pnpm", &["run", "typecheck"])?;
        sh("pnpm", &["run", "test"])?;
    }
    if !opts.skip_extension {
        step("Extension gate");
        sh("node", &["apps/extension/build.mjs"])?;
        sh("node", &["--test", "apps/extension/**/*.test.mjs"])?;
    }
    Ok(())
}

pub fn run(opts: &Options) -> Result<(), String> {
    run_gates(opts)?;
    step("All gates passed");
    Ok(())
}
