import { GITHUB_REPO_SLUG } from "@adm/plugin-contract/site"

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
  version: string | null
  publishedAt: string | null
  releaseUrl: string
  source: "github" | "fallback"
  notes: string[]
  assets: ReleaseAssetInfo[]
}

function buildFallbackRelease(repo: string): ReleaseSummary {
  return {
    version: null,
    publishedAt: null,
    // The plain releases listing always resolves, even before the first tagged release exists.
    releaseUrl: `https://github.com/${repo}/releases`,
    source: "fallback",
    notes: [],
    assets: [],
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
  const repo = env.GITHUB_REPO || GITHUB_REPO_SLUG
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
      publishedAt: data.published_at ? data.published_at.slice(0, 10) : null,
      releaseUrl: data.html_url || fallback.releaseUrl,
      source: "github",
      notes,
      assets: mappedAssets,
    }
  } catch {
    return fallback
  }
}
