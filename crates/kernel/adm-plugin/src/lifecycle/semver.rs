use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SemVerError {
    #[error("invalid semantic version: '{0}'")]
    InvalidVersion(String),
    #[error("invalid version requirement: '{0}'")]
    InvalidRequirement(String),
}

/// Lightweight SemVer 2.0 representation supporting `major.minor.patch[-pre]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre: Option<String>,
}

impl SemVer {
    pub fn new(major: u64, minor: u64, patch: u64, pre: Option<String>) -> Self {
        Self {
            major,
            minor,
            patch,
            pre,
        }
    }

    /// Parse `major.minor.patch[-pre][+build]` (optional leading `v`/`V`).
    pub fn parse(input: &str) -> std::result::Result<Self, SemVerError> {
        let trimmed = input.trim();
        let raw = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);

        // Build metadata (`+...`) is ignored for version precedence per SemVer 2.0.
        let without_build = raw.split('+').next().unwrap_or("");
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) => {
                if p.is_empty() || p.split('.').any(|seg| seg.is_empty()) {
                    return Err(SemVerError::InvalidVersion(input.to_string()));
                }
                (c, Some(p.to_string()))
            }
            None => (without_build, None),
        };

        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(SemVerError::InvalidVersion(input.to_string()));
        }
        let major = parse_numeric_part(parts[0], input)?;
        let minor = parse_numeric_part(parts[1], input)?;
        let patch = parse_numeric_part(parts[2], input)?;

        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn parse_numeric_part(part: &str, original: &str) -> std::result::Result<u64, SemVerError> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SemVerError::InvalidVersion(original.to_string()));
    }
    part.parse::<u64>()
        .map_err(|_| SemVerError::InvalidVersion(original.to_string()))
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.pre {
            Some(pre) => write!(f, "{}.{}.{}-{}", self.major, self.minor, self.patch, pre),
            None => write!(f, "{}.{}.{}", self.major, self.minor, self.patch),
        }
    }
}

impl FromStr for SemVer {
    type Err = SemVerError;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| compare_prerelease(self.pre.as_deref(), other.pre.as_deref()))
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut it_a = pa.split('.');
            let mut it_b = pb.split('.');
            loop {
                match (it_a.next(), it_b.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let na = sa.parse::<u64>().ok();
                        let nb = sb.parse::<u64>().ok();
                        let ord = match (na, nb) {
                            (Some(x), Some(y)) => x.cmp(&y),
                            (Some(_), None) => Ordering::Less,
                            (None, Some(_)) => Ordering::Greater,
                            (None, None) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ComparatorOp {
    Exact,
    Greater,
    GreaterEq,
    Less,
    LessEq,
    Tilde,
    Caret,
    Wildcard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PartialVersion {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Option<String>,
}

impl PartialVersion {
    fn to_lower_bound(&self) -> SemVer {
        SemVer {
            major: self.major.unwrap_or(0),
            minor: self.minor.unwrap_or(0),
            patch: self.patch.unwrap_or(0),
            pre: self.pre.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparator {
    op: ComparatorOp,
    version: PartialVersion,
}

impl Comparator {
    fn parse(raw: &str) -> std::result::Result<Self, SemVerError> {
        let token = raw.trim();
        if token.is_empty() {
            return Err(SemVerError::InvalidRequirement(raw.to_string()));
        }
        if token == "*" || token == "x" || token == "X" {
            return Ok(Self {
                op: ComparatorOp::Wildcard,
                version: PartialVersion {
                    major: None,
                    minor: None,
                    patch: None,
                    pre: None,
                },
            });
        }

        let (op, rest) = if let Some(r) = token.strip_prefix(">=") {
            (ComparatorOp::GreaterEq, r)
        } else if let Some(r) = token.strip_prefix("<=") {
            (ComparatorOp::LessEq, r)
        } else if let Some(r) = token.strip_prefix('>') {
            (ComparatorOp::Greater, r)
        } else if let Some(r) = token.strip_prefix('<') {
            (ComparatorOp::Less, r)
        } else if let Some(r) = token.strip_prefix('=') {
            (ComparatorOp::Exact, r)
        } else if let Some(r) = token.strip_prefix('^') {
            (ComparatorOp::Caret, r)
        } else if let Some(r) = token.strip_prefix('~') {
            (ComparatorOp::Tilde, r)
        } else {
            (ComparatorOp::Exact, token)
        };

        let rest = rest.trim();
        let rest = rest
            .strip_prefix('v')
            .or_else(|| rest.strip_prefix('V'))
            .unwrap_or(rest);
        let version = parse_partial_version(rest, raw)?;

        let effective_op = if op == ComparatorOp::Exact
            && (version.minor.is_none() || version.patch.is_none())
            && rest.contains('*')
        {
            ComparatorOp::Wildcard
        } else {
            op
        };

        Ok(Self {
            op: effective_op,
            version,
        })
    }

    fn matches(&self, target: &SemVer) -> bool {
        let v = &self.version;
        match self.op {
            ComparatorOp::Wildcard => match (v.major, v.minor) {
                (None, _) => true,
                (Some(maj), None) => target.major == maj,
                (Some(maj), Some(min)) => target.major == maj && target.minor == min,
            },
            ComparatorOp::Exact => {
                let lower = v.to_lower_bound();
                if v.minor.is_none() {
                    target.major == lower.major
                } else if v.patch.is_none() {
                    target.major == lower.major && target.minor == lower.minor
                } else {
                    target == &lower
                }
            }
            ComparatorOp::Greater => target > &v.to_lower_bound(),
            ComparatorOp::GreaterEq => target >= &v.to_lower_bound(),
            ComparatorOp::Less => target < &v.to_lower_bound(),
            ComparatorOp::LessEq => target <= &v.to_lower_bound(),
            ComparatorOp::Tilde => {
                let lower = v.to_lower_bound();
                if target < &lower {
                    return false;
                }
                let upper = match (v.major, v.minor) {
                    (Some(maj), Some(min)) => SemVer::new(maj, min.saturating_add(1), 0, None),
                    (Some(maj), None) => SemVer::new(maj.saturating_add(1), 0, 0, None),
                    (None, _) => return true,
                };
                target < &upper
            }
            ComparatorOp::Caret => {
                let lower = v.to_lower_bound();
                if target < &lower {
                    return false;
                }
                let upper = match (v.major, v.minor, v.patch) {
                    (Some(maj), _, _) if maj > 0 => SemVer::new(maj.saturating_add(1), 0, 0, None),
                    (Some(0), Some(min), _) if min > 0 => {
                        SemVer::new(0, min.saturating_add(1), 0, None)
                    }
                    (Some(0), Some(0), Some(pat)) => {
                        SemVer::new(0, 0, pat.saturating_add(1), None)
                    }
                    (Some(0), Some(0), None) => SemVer::new(0, 1, 0, None),
                    (Some(0), None, _) => SemVer::new(1, 0, 0, None),
                    _ => return true,
                };
                target < &upper
            }
        }
    }
}

fn parse_partial_version(
    rest: &str,
    original: &str,
) -> std::result::Result<PartialVersion, SemVerError> {
    if rest.is_empty() {
        return Err(SemVerError::InvalidRequirement(original.to_string()));
    }
    let without_build = rest.split('+').next().unwrap_or("");
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => {
            if p.is_empty() || p.split('.').any(|seg| seg.is_empty()) {
                return Err(SemVerError::InvalidRequirement(original.to_string()));
            }
            (c, Some(p.to_string()))
        }
        None => (without_build, None),
    };

    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err(SemVerError::InvalidRequirement(original.to_string()));
    }

    let parse_opt = |s: &str| -> std::result::Result<Option<u64>, SemVerError> {
        if s == "*" || s == "x" || s == "X" {
            return Ok(None);
        }
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SemVerError::InvalidRequirement(original.to_string()));
        }
        s.parse::<u64>()
            .map(Some)
            .map_err(|_| SemVerError::InvalidRequirement(original.to_string()))
    };

    let major = parse_opt(parts[0])?;
    let minor = if parts.len() >= 2 {
        parse_opt(parts[1])?
    } else {
        None
    };
    let patch = if parts.len() == 3 {
        parse_opt(parts[2])?
    } else {
        None
    };

    Ok(PartialVersion {
        major,
        minor,
        patch,
        pre,
    })
}

/// Comma-separated conjunction of SemVer comparators (e.g. `>=1.0.0, <2.0.0`, `^0.2.3`, `~1.4`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionReq {
    comparators: Vec<Comparator>,
}

impl VersionReq {
    pub fn parse(input: &str) -> std::result::Result<Self, SemVerError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(SemVerError::InvalidRequirement(input.to_string()));
        }
        let mut comparators = Vec::new();
        for part in trimmed.split(',') {
            comparators.push(Comparator::parse(part)?);
        }
        Ok(Self { comparators })
    }

    pub fn matches(&self, version: &SemVer) -> bool {
        self.comparators.iter().all(|c| c.matches(version))
    }
}

impl FromStr for VersionReq {
    type Err = SemVerError;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Convenience helper: parse both strings and evaluate `version` against `req`.
pub fn satisfies(version: &str, req: &str) -> std::result::Result<bool, SemVerError> {
    let v = SemVer::parse(version)?;
    let r = VersionReq::parse(req)?;
    Ok(r.matches(&v))
}
