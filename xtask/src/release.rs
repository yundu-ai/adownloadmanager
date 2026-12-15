//! `cargo xtask release`: gate → bump → commit → tag → push → follow the packaging workflow.
//!
//! The tag push triggers `.github/workflows/release.yml`, which builds the Windows,
//! macOS and Linux installers on their native runners and publishes the GitHub Release.
//! Packaging cannot run locally because each installer needs its own OS toolchain.

use std::thread::sleep;
use std::time::Duration;

use crate::cmd::{output, run as sh, step};
use crate::gate;
use crate::version::{self, Version};

const RELEASE_BRANCH: &str = "main";
const RELEASE_WORKFLOW: &str = "release.yml";

#[derive(Debug)]
pub struct Options {
    pub bump: String,
    pub dry_run: bool,
    pub skip_gate: bool,
    pub gate: gate::Options,
    pub watch: bool,
    pub remote: String,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut opts = Self {
            bump: String::new(),
            dry_run: false,
            skip_gate: false,
            gate: gate::Options::default(),
            watch: true,
            remote: "origin".into(),
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--dry-run" => opts.dry_run = true,
                "--skip-gate" => opts.skip_gate = true,
                "--no-watch" => opts.watch = false,
                "--skip" => opts
                    .gate
                    .apply_skip(it.next().ok_or("--skip needs a value")?)?,
                "--remote" => opts.remote = it.next().ok_or("--remote needs a value")?.clone(),
                flag if flag.starts_with('-') => {
                    return Err(format!("unknown release option `{flag}`"));
                }
                spec if opts.bump.is_empty() => opts.bump = spec.to_string(),
                extra => return Err(format!("unexpected argument `{extra}`")),
            }
        }
        if opts.bump.is_empty() {
            return Err("missing version: `cargo xtask release <patch|minor|major|X.Y.Z>`".into());
        }
        Ok(opts)
    }
}

pub fn run(opts: &Options) -> Result<(), String> {
    step("Preflight");
    preflight(&opts.remote, opts.watch && !opts.dry_run, opts.dry_run)?;
    let current = version::current()?;
    let next = current.bump(&opts.bump)?;
    let tag = format!("v{next}");
    ensure_tag_is_free(&tag, &opts.remote)?;
    println!("Releasing {current} -> {next} (tag {tag})");

    if opts.skip_gate {
        step("Gates skipped (--skip-gate); CI will still run them");
    } else {
        gate::run_gates(&opts.gate)?;
    }

    if opts.dry_run {
        step("Dry run: nothing changed");
        println!("Would bump the version in:");
        println!(
            "  {}, {}, {}",
            version::CARGO_TOML,
            version::WEB_PACKAGE_JSON,
            version::HOME_LOCALES.join(", ")
        );
        println!(
            "Would commit `chore(release): {tag}`, tag {tag}, and push {RELEASE_BRANCH} + {tag} to {}.",
            opts.remote
        );
        return Ok(());
    }

    step(&format!("Bump version to {next}"));
    let mut files = version::write_all(current, next)?;
    sh("cargo", &["update", "--workspace", "--offline"])?;
    files.push("Cargo.lock");
    sh("git", &[&["add", "--"][..], &files].concat())?;
    sh("git", &["commit", "-m", &format!("chore(release): {tag}")])?;
    sh("git", &["tag", "-a", &tag, "-m", &format!("Release {tag}")])?;

    step("Push");
    push(&opts.remote, &tag)?;

    if opts.watch {
        watch(&tag, next)?;
    } else {
        println!(
            "Pushed {tag}. Follow it with: gh run list --workflow {RELEASE_WORKFLOW} --branch {tag}"
        );
    }
    Ok(())
}

/// Refuse to release from anything but a clean, up-to-date `main`.
fn preflight(remote: &str, need_gh: bool, dry_run: bool) -> Result<(), String> {
    let branch = output("git", &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if branch != RELEASE_BRANCH {
        return Err(format!(
            "releases are cut from `{RELEASE_BRANCH}`, but HEAD is on `{branch}`"
        ));
    }
    let dirty = output("git", &["status", "--porcelain"])?;
    if !dirty.is_empty() {
        let msg = format!("working tree is not clean; commit or stash first:\n{dirty}");
        if !dry_run {
            return Err(msg);
        }
        println!("Warning (ignored in --dry-run): {msg}");
    }
    sh(
        "git",
        &["fetch", "--quiet", "--tags", remote, RELEASE_BRANCH],
    )?;
    let local = output("git", &["rev-parse", "HEAD"])?;
    let upstream = output("git", &["rev-parse", &format!("{remote}/{RELEASE_BRANCH}")])?;
    if local != upstream {
        let base = output(
            "git",
            &["merge-base", "HEAD", &format!("{remote}/{RELEASE_BRANCH}")],
        )?;
        if base != upstream {
            return Err(format!("`{RELEASE_BRANCH}` is behind {remote}; pull first"));
        }
        println!(
            "Note: {} unpushed commit(s) on {RELEASE_BRANCH} will ship with this release",
            count_ahead(remote)?
        );
    }
    if need_gh {
        output("gh", &["auth", "status"])
            .map_err(|_| "`gh` is not logged in; run `gh auth login` or pass --no-watch")?;
    }
    Ok(())
}

fn count_ahead(remote: &str) -> Result<String, String> {
    output(
        "git",
        &[
            "rev-list",
            "--count",
            &format!("{remote}/{RELEASE_BRANCH}..HEAD"),
        ],
    )
}

fn ensure_tag_is_free(tag: &str, remote: &str) -> Result<(), String> {
    if !output("git", &["tag", "--list", tag])?.is_empty() {
        return Err(format!("tag {tag} already exists locally"));
    }
    if !output(
        "git",
        &["ls-remote", "--tags", remote, &format!("refs/tags/{tag}")],
    )?
    .is_empty()
    {
        return Err(format!("tag {tag} already exists on {remote}"));
    }
    Ok(())
}

/// Push the release commit and its tag together so neither lands without the other.
fn push(remote: &str, tag: &str) -> Result<(), String> {
    sh("git", &["push", "--atomic", remote, RELEASE_BRANCH, tag]).map_err(|err| {
        format!(
            "{err}\nNothing was pushed. To undo the local release commit and tag:\n  \
             git tag -d {tag} && git reset --hard HEAD~1"
        )
    })
}

/// Wait for the tag-triggered packaging run, stream it, then print the release URL.
fn watch(tag: &str, version: Version) -> Result<(), String> {
    step(&format!(
        "Packaging installers for {version} on GitHub Actions"
    ));
    let run_id = find_run(tag)?;
    sh(
        "gh",
        &["run", "watch", &run_id, "--exit-status", "--interval", "15"],
    )
    .map_err(|err| format!("{err}\nInspect it with: gh run view {run_id} --log-failed"))?;
    let url = output(
        "gh",
        &["release", "view", tag, "--json", "url", "--jq", ".url"],
    )?;
    step(&format!("Released {tag}: {url}"));
    Ok(())
}

/// GitHub registers the run a few seconds after the push; poll for up to ~2 minutes.
fn find_run(tag: &str) -> Result<String, String> {
    for _ in 0..24 {
        let id = output(
            "gh",
            &[
                "run",
                "list",
                "--workflow",
                RELEASE_WORKFLOW,
                "--branch",
                tag,
                "--event",
                "push",
                "--limit",
                "1",
                "--json",
                "databaseId",
                "--jq",
                ".[0].databaseId // empty",
            ],
        )?;
        if !id.is_empty() {
            return Ok(id);
        }
        sleep(Duration::from_secs(5));
    }
    Err(format!(
        "no {RELEASE_WORKFLOW} run appeared for {tag}; check the Actions tab"
    ))
}
