import { getWorkerEnv } from "./runtime"

export interface ReleaseAssetInfo {
  platform: "macos-arm64" | "macos-x64" | "windows-x64" | "linux-deb" | "linux-appimage" | "portable"
  label: string
  format: string
  filename: string
  downloadUrl: string
  sizeLabel: string
  portable: boolean
}

export interface ReleaseSummary {
  version: string
  publishedAt: string
  releaseUrl: string
  source: "github" | "fallback"
  notes: string[]
  assets: ReleaseAssetInfo[]
}

function buildFallbackRelease(repo: string): ReleaseSummary {
  const releaseUrl = `https://github.com/${repo}/releases/latest`
  return {
    version: "0.1.0",
    publishedAt: "2026-12-13",
    releaseUrl,
    source: "fallback",
    notes: [
      "Pure-Rust 9-crate workspace with DynamicSegmentScheduler work-stealing engine",
      "Pure-Rust HLS / MPEG-DASH lossless TS-to-MP4 and fMP4 remuxer (zero FFmpeg required)",
      "5-browser Manifest V3 extension (Chrome, Edge, Brave, Opera, Firefox) with Shadow DOM media panel",
      "Unified Plugin Platform supporting declarative Capture Rules, sandboxed JS/TS (oxc + boa_engine), and Wasm WIT",
    ],
    assets: [
      {
        platform: "macos-arm64",
        label: "macOS (Apple Silicon)",
        format: ".dmg",
        filename: "ADM-0.1.0-arm64.dmg",
        downloadUrl: releaseUrl,
        sizeLabel: "~14 MB",
        portable: false,
      },
      {
        platform: "macos-x64",
        label: "macOS (Intel x64)",
        format: ".dmg",
        filename: "ADM-0.1.0-x86_64.dmg",
        downloadUrl: releaseUrl,
        sizeLabel: "~15 MB",
        portable: false,
      },
      {
        platform: "windows-x64",
        label: "Windows x64 Installer",
        format: ".exe (NSIS)",
        filename: "ADM-0.1.0-x64-setup.exe",
        downloadUrl: releaseUrl,
        sizeLabel: "~12 MB",
        portable: false,
      },
      {
        platform: "portable",
        label: "Windows x64 Portable",
        format: ".zip (Portable Mode)",
        filename: "ADM-0.1.0-windows-portable.zip",
        downloadUrl: releaseUrl,
        sizeLabel: "~11 MB",
        portable: true,
      },
      {
        platform: "linux-deb",
        label: "Linux Debian / Ubuntu",
        format: ".deb",
        filename: "adm_0.1.0_amd64.deb",
        downloadUrl: releaseUrl,
        sizeLabel: "~13 MB",
        portable: false,
      },
      {
        platform: "linux-appimage",
        label: "Linux Universal",
        format: ".AppImage",
        filename: "ADM-0.1.0-x86_64.AppImage",
        downloadUrl: releaseUrl,
        sizeLabel: "~14 MB",
        portable: true,
      },
    ],
  }
}

interface GitHubReleaseResponse {
  tag_name?: string
  published_at?: string
  html_url?: string
  body?: string
  assets?: Array<{
    name: string
    browser_download_url: string
    size: number
  }>
}

function formatMegabytes(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export async function fetchLatestRelease(): Promise<ReleaseSummary> {
  const env = getWorkerEnv()
  const repo = env.GITHUB_REPO || "adm-project/adownloadmanager"
  const fallback = buildFallbackRelease(repo)

  try {
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), 2500)
    const resp = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
      signal: controller.signal,
      headers: {
        Accept: "application/vnd.github+json",
        "User-Agent": "ADM-Web/1.0",
      },
    })
    clearTimeout(timer)

    if (!resp.ok) {
      return fallback
    }

    const data = (await resp.json()) as GitHubReleaseResponse
    if (!data.tag_name) {
      return fallback
    }

    const mappedAssets: ReleaseAssetInfo[] = []
    for (const asset of data.assets ?? []) {
      const lower = asset.name.toLowerCase()
      if (lower.endsWith(".dmg") && lower.includes("arm64")) {
        mappedAssets.push({
          platform: "macos-arm64",
          label: "macOS (Apple Silicon)",
          format: ".dmg",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: false,
        })
      } else if (lower.endsWith(".dmg")) {
        mappedAssets.push({
          platform: "macos-x64",
          label: "macOS (Intel x64)",
          format: ".dmg",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: false,
        })
      } else if (lower.endsWith(".exe")) {
        mappedAssets.push({
          platform: "windows-x64",
          label: "Windows x64 Installer",
          format: ".exe (NSIS)",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: false,
        })
      } else if (lower.endsWith(".zip") && lower.includes("portable")) {
        mappedAssets.push({
          platform: "portable",
          label: "Windows x64 Portable",
          format: ".zip (Portable Mode)",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: true,
        })
      } else if (lower.endsWith(".deb")) {
        mappedAssets.push({
          platform: "linux-deb",
          label: "Linux Debian / Ubuntu",
          format: ".deb",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: false,
        })
      } else if (lower.endsWith(".appimage")) {
        mappedAssets.push({
          platform: "linux-appimage",
          label: "Linux Universal",
          format: ".AppImage",
          filename: asset.name,
          downloadUrl: asset.browser_download_url,
          sizeLabel: formatMegabytes(asset.size),
          portable: true,
        })
      }
    }

    const notes = (data.body ?? "")
      .split("\n")
      .map((line) => line.replace(/^[-*]\s*/, "").trim())
      .filter((line) => line.length > 0 && !line.startsWith("#"))
      .slice(0, 6)

    return {
      version: data.tag_name.replace(/^v/i, ""),
      publishedAt: (data.published_at ?? fallback.publishedAt).slice(0, 10),
      releaseUrl: data.html_url || fallback.releaseUrl,
      source: "github",
      notes: notes.length > 0 ? notes : fallback.notes,
      assets: mappedAssets.length > 0 ? mappedAssets : fallback.assets,
    }
  } catch {
    return fallback
  }
}
