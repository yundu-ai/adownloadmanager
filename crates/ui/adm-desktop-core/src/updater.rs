use serde::Deserialize;
use std::cmp::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

pub const DEFAULT_RELEASES_API_URL: &str =
    "https://api.github.com/repos/yundu-ai/adownloadmanager/releases/latest";
pub const ENV_UPDATE_API_URL: &str = "ADM_UPDATE_API_URL";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const HTTP_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPlatform {
    Windows,
    MacOs,
    Linux,
}

impl TargetPlatform {
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub content_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_name: String,
    pub release_notes: String,
    pub html_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate {
        current_version: String,
        latest_version: String,
        checked_at_unix: u64,
    },
    UpdateAvailable {
        info: UpdateInfo,
        checked_at_unix: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateCheckStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_version: String,
        checked_at_unix: u64,
    },
    Available(UpdateInfo),
    Error(String),
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<String>,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_prerelease(&self.prerelease, &other.prerelease))
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &[String], b: &[String]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater, // stable > prerelease
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in a.iter().zip(b.iter()) {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.len().cmp(&b.len())
        }
    }
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = stripped.split('+').next()?.trim();
    if without_build.is_empty() {
        return None;
    }
    let (core, pre_raw) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let prerelease = match pre_raw {
        Some(p) if !p.is_empty() => {
            let ids: Vec<String> = p.split('.').map(str::to_string).collect();
            if ids.iter().any(|s| s.is_empty()) {
                return None;
            }
            ids
        }
        Some(_) => return None,
        None => Vec::new(),
    };
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Normalize a version tag (e.g. `"v1.2.3"` -> `"1.2.3"`).
pub fn normalize_version_str(raw: &str) -> String {
    let t = raw.trim();
    t.strip_prefix('v')
        .or_else(|| t.strip_prefix('V'))
        .unwrap_or(t)
        .to_string()
}

/// Returns `true` when `candidate` is a valid SemVer strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    cand > cur
}

fn is_checksum_or_signature(lower_name: &str) -> bool {
    [
        ".sha256", ".sha512", ".sha1", ".md5", ".sig", ".asc", ".txt", ".json",
    ]
    .iter()
    .any(|ext| lower_name.ends_with(ext))
}

fn matches_host_arch(lower_name: &str) -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        lower_name.contains("arm64") || lower_name.contains("aarch64")
    }
    #[cfg(target_arch = "x86_64")]
    {
        lower_name.contains("x86_64")
            || lower_name.contains("x64")
            || lower_name.contains("amd64")
            || lower_name.contains("intel")
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = lower_name;
        false
    }
}

/// Pick the best native installer asset for `platform`, ignoring checksums/signatures.
pub fn select_platform_asset<'a>(
    assets: &'a [ReleaseAsset],
    platform: TargetPlatform,
) -> Option<&'a ReleaseAsset> {
    let valid: Vec<(&ReleaseAsset, String)> = assets
        .iter()
        .filter(|a| !a.browser_download_url.trim().is_empty())
        .map(|a| (a, a.name.to_ascii_lowercase()))
        .filter(|(_, lower)| !is_checksum_or_signature(lower))
        .collect();

    let preferred_exts: &[&str] = match platform {
        TargetPlatform::Windows => &[".exe", ".msi"],
        TargetPlatform::MacOs => &[".dmg", ".pkg", ".app.tar.gz"],
        TargetPlatform::Linux => &[".appimage", ".deb"],
    };

    for ext in preferred_exts {
        let mut candidates: Vec<&(&ReleaseAsset, String)> = valid
            .iter()
            .filter(|(_, lower)| lower.ends_with(ext))
            .collect();
        if candidates.is_empty() {
            continue;
        }
        if let Some((asset, _)) = candidates
            .iter()
            .copied()
            .find(|(_, lower)| matches_host_arch(lower))
        {
            return Some(asset);
        }
        return Some(candidates.remove(0).0);
    }
    None
}

/// Gate automatic periodic update checks using `quick_update_enabled`, `interval_days`,
/// and the persisted `last_update_check_unix` timestamp.
pub fn should_auto_check(
    enabled: bool,
    interval_days: u32,
    last_check_unix: Option<u64>,
    now_unix: u64,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(last) = last_check_unix.filter(|&ts| ts > 0) else {
        return true;
    };
    if last > now_unix {
        return false;
    }
    let interval_secs = (interval_days.clamp(1, 90) as u64).saturating_mul(86_400);
    now_unix.saturating_sub(last) >= interval_secs
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn resolve_update_api_url(api_url_override: Option<&str>) -> String {
    if let Some(u) = api_url_override.map(str::trim).filter(|s| !s.is_empty()) {
        return u.to_string();
    }
    if let Ok(env_url) = std::env::var(ENV_UPDATE_API_URL) {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_RELEASES_API_URL.to_string()
}

pub fn parse_github_release_json(
    bytes: &[u8],
    current_version: &str,
    platform: TargetPlatform,
    checked_at_unix: u64,
) -> Result<UpdateCheckOutcome, String> {
    let payload: GitHubReleasePayload =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid GitHub Releases JSON: {e}"))?;
    let latest_version = normalize_version_str(&payload.tag_name);
    if latest_version.is_empty() {
        return Err("GitHub release payload missing tag_name".into());
    }
    let current_norm = normalize_version_str(current_version);
    if !is_newer_version(&current_norm, &payload.tag_name) {
        return Ok(UpdateCheckOutcome::UpToDate {
            current_version: current_norm,
            latest_version,
            checked_at_unix,
        });
    }

    let matched = select_platform_asset(&payload.assets, platform);
    let release_name = payload
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("ADM {}", payload.tag_name));

    Ok(UpdateCheckOutcome::UpdateAvailable {
        info: UpdateInfo {
            current_version: current_norm,
            latest_version,
            tag_name: payload.tag_name,
            release_name,
            release_notes: payload.body.unwrap_or_default().trim().to_string(),
            html_url: payload.html_url,
            published_at: payload.published_at,
            asset_name: matched.map(|a| a.name.clone()),
            asset_download_url: matched.map(|a| a.browser_download_url.clone()),
            asset_size: matched.map(|a| a.size),
        },
        checked_at_unix,
    })
}

/// Pure-Rust GitHub Releases Quick Update client.
#[derive(Debug, Clone)]
pub struct QuickUpdater {
    endpoint: String,
    platform: TargetPlatform,
}

impl Default for QuickUpdater {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickUpdater {
    pub fn new() -> Self {
        Self {
            endpoint: resolve_update_api_url(None),
            platform: TargetPlatform::current(),
        }
    }

    pub fn with_endpoint(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            platform: TargetPlatform::current(),
        }
    }

    pub fn with_platform(mut self, platform: TargetPlatform) -> Self {
        self.platform = platform;
        self
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub async fn check(&self, current_version: &str) -> Result<UpdateCheckOutcome, String> {
        let parsed = Url::parse(&self.endpoint)
            .map_err(|e| format!("invalid update API URL '{}': {e}", self.endpoint))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(format!(
                "unsupported update URL scheme: {}",
                parsed.scheme()
            ));
        }

        let mut builder = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent(format!("ADM/{current_version}"));
        if matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "::1")) {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .map_err(|e| format!("failed to build HTTP client: {e}"))?;

        let resp = client
            .get(parsed)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("update request failed: {e}"))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(format!(
                "GitHub Releases API returned HTTP {}",
                status.as_u16()
            ));
        }

        let body = resp
            .bytes()
            .await
            .map_err(|e| format!("failed reading update response: {e}"))?;
        parse_github_release_json(&body, current_version, self.platform, now_unix_secs())
    }
}

/// Convenience helper for checking updates with an optional override URL (or `ADM_UPDATE_API_URL`).
pub async fn check_for_updates(
    api_url_override: Option<&str>,
    current_version: &str,
) -> Result<UpdateCheckOutcome, String> {
    let endpoint = resolve_update_api_url(api_url_override);
    QuickUpdater::with_endpoint(endpoint)
        .check(current_version)
        .await
}

/// Validate that `raw_url` is a clean `http://` or `https://` URL without control characters.
pub fn validate_release_url(raw_url: &str) -> Result<String, String> {
    let trimmed = raw_url.trim();
    if trimmed.chars().any(char::is_control) {
        return Err("release URL must not contain control characters".into());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("invalid release URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("release URL must use http or https".into());
    }
    let url_str = parsed.as_str();
    if !(url_str.starts_with("http://") || url_str.starts_with("https://"))
        || url_str.chars().any(char::is_control)
    {
        return Err(
            "release URL must start with http:// or https:// without control characters".into(),
        );
    }
    Ok(url_str.to_string())
}

pub fn open_release_command_for_os(url_str: &str, target_os: &str) -> (&'static str, Vec<String>) {
    match target_os {
        "windows" => (
            "rundll32.exe",
            vec!["url.dll,FileProtocolHandler".into(), url_str.to_string()],
        ),
        "macos" => ("open", vec![url_str.to_string()]),
        _ => ("xdg-open", vec![url_str.to_string()]),
    }
}

/// Safely open an `http://` or `https://` release page URL in the OS default browser.
pub fn open_release_url(raw_url: &str) -> Result<(), String> {
    let url_str = validate_release_url(raw_url)?;
    let (program, args) = open_release_command_for_os(&url_str, std::env::consts::OS);
    std::process::Command::new(program)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open release URL: {e}"))
}
