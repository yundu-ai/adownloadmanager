//! Version parsing, bumping, and rewriting the files that carry the release version.

use std::fmt;
use std::fs;

use crate::cmd::root;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    /// Parse a plain `X.Y.Z` (an optional leading `v` is accepted).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim().trim_start_matches('v');
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("`{raw}` is not an X.Y.Z version"));
        }
        let num = |p: &str| {
            p.parse::<u64>()
                .map_err(|_| format!("`{raw}` is not an X.Y.Z version"))
        };
        Ok(Self {
            major: num(parts[0])?,
            minor: num(parts[1])?,
            patch: num(parts[2])?,
        })
    }

    /// Resolve `patch` / `minor` / `major` / `X.Y.Z` against the current version.
    /// The result must be strictly newer, so a release never reuses or rewinds a tag.
    pub fn bump(self, spec: &str) -> Result<Self, String> {
        let next = match spec {
            "patch" => Self {
                patch: self.patch + 1,
                ..self
            },
            "minor" => Self {
                minor: self.minor + 1,
                patch: 0,
                ..self
            },
            "major" => Self {
                major: self.major + 1,
                minor: 0,
                patch: 0,
            },
            explicit => Self::parse(explicit)?,
        };
        if next <= self {
            return Err(format!(
                "new version {next} must be greater than the current {self}"
            ));
        }
        Ok(next)
    }
}

/// Files that carry the product version, relative to the workspace root.
pub const CARGO_TOML: &str = "Cargo.toml";
pub const WEB_PACKAGE_JSON: &str = "apps/web/package.json";
pub const HOME_LOCALES: [&str; 2] = [
    "apps/web/src/locales/en/home.json",
    "apps/web/src/locales/zh-CN/home.json",
];

/// Read `[workspace.package] version` from the root `Cargo.toml`.
pub fn current() -> Result<Version, String> {
    let text = read(CARGO_TOML)?;
    let line = workspace_version_line(&text)
        .ok_or("no `version` under [workspace.package] in Cargo.toml")?;
    Version::parse(line.split('"').nth(1).unwrap_or_default())
}

/// Locate the `version = "..."` line inside `[workspace.package]`.
fn workspace_version_line(text: &str) -> Option<&str> {
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == "[workspace.package]";
        } else if in_section && trimmed.starts_with("version") && trimmed.contains('=') {
            return Some(line);
        }
    }
    None
}

/// Replace the first occurrence of `from` with `to`, failing if `from` is absent.
pub fn replace_once(text: &str, from: &str, to: &str, file: &str) -> Result<String, String> {
    if !text.contains(from) {
        return Err(format!("expected `{from}` in {file}"));
    }
    Ok(text.replacen(from, to, 1))
}

/// Rewrite every version-carrying file from `old` to `new`. Returns the touched paths.
pub fn write_all(old: Version, new: Version) -> Result<Vec<&'static str>, String> {
    let mut touched = Vec::new();

    let cargo = read(CARGO_TOML)?;
    let line = workspace_version_line(&cargo).ok_or("no workspace version in Cargo.toml")?;
    let updated_line = line.replacen(&format!("\"{old}\""), &format!("\"{new}\""), 1);
    write(CARGO_TOML, &cargo.replacen(line, &updated_line, 1))?;
    touched.push(CARGO_TOML);

    let web = read(WEB_PACKAGE_JSON)?;
    let web = replace_once(
        &web,
        &format!("\"version\": \"{old}\""),
        &format!("\"version\": \"{new}\""),
        WEB_PACKAGE_JSON,
    )?;
    write(WEB_PACKAGE_JSON, &web)?;
    touched.push(WEB_PACKAGE_JSON);

    for file in HOME_LOCALES {
        let text = read(file)?;
        let text = replace_once(
            &text,
            &format!("\"pillVersion\": \"v{old}\""),
            &format!("\"pillVersion\": \"v{new}\""),
            file,
        )?;
        write(file, &text)?;
        touched.push(file);
    }
    Ok(touched)
}

fn read(rel: &str) -> Result<String, String> {
    fs::read_to_string(root().join(rel)).map_err(|e| format!("cannot read {rel}: {e}"))
}

fn write(rel: &str, text: &str) -> Result<(), String> {
    fs::write(root().join(rel), text).map_err(|e| format!("cannot write {rel}: {e}"))
}

#[cfg(test)]
pub(crate) fn version_line_for_tests(text: &str) -> Option<&str> {
    workspace_version_line(text)
}
