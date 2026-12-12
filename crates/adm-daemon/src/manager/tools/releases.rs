use adm_ipc::ExternalToolKindDto;

pub(crate) async fn fetch_github_release_asset_and_sha(
    client: &reqwest::Client,
    repo: &str,
    os: &str,
    arch: &str,
) -> Option<(String, Option<String>)> {
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let assets = json.get("assets")?.as_array()?;
    let os_kw = match os {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    let arch_kw = match arch {
        "aarch64" | "arm64" => "aarch64",
        _ => "x86_64",
    };
    let chosen = assets.iter().find(|a| {
        let name = a
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        name.contains(os_kw) && name.contains(arch_kw)
    })?;
    let url = chosen.get("browser_download_url")?.as_str()?.to_string();
    let sha = chosen
        .get("digest")
        .and_then(|d| d.as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.to_ascii_lowercase());
    Some((url, sha))
}

pub(crate) async fn fetch_sha256_from_sums(
    client: &reqwest::Client,
    sums_url: &str,
    asset_name: &str,
) -> Option<String> {
    let resp = client.get(sums_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && (name == asset_name || name.ends_with(&format!("/{asset_name}")))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub(crate) fn default_release_url(tool: ExternalToolKindDto, os: &str, arch: &str) -> Option<String> {
    match tool {
        ExternalToolKindDto::YtDlp => match (os, arch) {
            ("macos", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos".into())
            }
            ("windows", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe".into())
            }
            ("linux", "aarch64" | "arm64") => Some(
                "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
                    .into(),
            ),
            ("linux", _) => {
                Some("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux".into())
            }
            _ => None,
        },
        ExternalToolKindDto::Biliup => match (os, arch) {
            ("macos", "aarch64" | "arm64") => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-aarch64-macos.tar.xz"
                    .into(),
            ),
            ("macos", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-macos.tar.xz"
                    .into(),
            ),
            ("linux", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-linux.tar.xz"
                    .into(),
            ),
            ("windows", _) => Some(
                "https://github.com/biliup/biliup/releases/latest/download/biliupR-x86_64-windows.zip"
                    .into(),
            ),
            _ => None,
        },
        ExternalToolKindDto::DouyinOpenCli | ExternalToolKindDto::BilibiliCli => None,
    }
}
