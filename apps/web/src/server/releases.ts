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

interface WorkerCache {
  match(request: Request): Promise<Response | undefined>
  put(request: Request, response: Response): Promise<void>
}

const RELEASE_FETCH_TIMEOUT_MS = 8000
const RELEASE_USER_AGENT = "ADM-Web/1.0"
const RELEASE_CACHE_TTL_SECONDS = 600
const RELEASE_CACHE_NAMESPACE = "https://adm-release-cache.internal"

function formatMegabytes(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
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

export function toReleaseAsset(name: string, downloadUrl: string, sizeLabel: string): ReleaseAssetInfo | null {
  const lower = name.toLowerCase()
  if (lower.endsWith(".dmg") && lower.includes("arm64")) {
    return {
      platform: "macos-arm64",
      label: "macOS (Apple Silicon)",
      format: ".dmg",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: false,
    }
  }
  if (lower.endsWith(".dmg")) {
    return {
      platform: "macos-x64",
      label: "macOS (Intel x64)",
      format: ".dmg",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: false,
    }
  }
  if (lower.endsWith(".exe")) {
    return {
      platform: "windows-x64",
      label: "Windows x64 Installer",
      format: ".exe (NSIS)",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: false,
    }
  }
  if (lower.endsWith(".zip") && lower.includes("portable")) {
    return {
      platform: "portable",
      label: "Windows x64 Portable",
      format: ".zip (Portable Mode)",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: true,
    }
  }
  if (lower.endsWith(".deb")) {
    return {
      platform: "linux-deb",
      label: "Linux Debian / Ubuntu",
      format: ".deb",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: false,
    }
  }
  if (lower.endsWith(".appimage")) {
    return {
      platform: "linux-appimage",
      label: "Linux Universal",
      format: ".AppImage",
      filename: name,
      downloadUrl,
      sizeLabel,
      portable: true,
    }
  }
  return null
}

export function summarizeNotes(body: string | undefined): string[] {
  return (body ?? "")
    .split("\n")
    .map((line) =>
      line
        .trim()
        .replace(/^(?:[-*]\s*)+/, "")
        .trim(),
    )
    .filter((line) => line.length > 0 && !line.startsWith("#"))
    .slice(0, 6)
}

export function parseExpandedAssetsHtml(html: string): ReleaseAssetInfo[] {
  const assets: ReleaseAssetInfo[] = []
  for (const chunk of html.split("<li")) {
    const href = chunk.match(/href="(\/[^"]+\/releases\/download\/[^"]+)"/)?.[1]
    if (!href) {
      continue
    }
    const name = decodeURIComponent(href.split("/").pop() ?? "")
    const sizeLabel = chunk.match(/>([\d.]+\s(?:Bytes|KB|MB|GB))</)?.[1] ?? "—"
    const asset = toReleaseAsset(name, `https://github.com${href}`, sizeLabel)
    if (asset) {
      assets.push(asset)
    }
  }
  return assets
}

async function fetchReleaseFromApi(repo: string): Promise<ReleaseSummary | null> {
  try {
    const resp = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
      signal: AbortSignal.timeout(RELEASE_FETCH_TIMEOUT_MS),
      headers: {
        Accept: "application/vnd.github+json",
        "User-Agent": RELEASE_USER_AGENT,
      },
    })
    if (!resp.ok) {
      console.warn("release_api_failed", { repo, status: resp.status })
      return null
    }

    const data = (await resp.json()) as GitHubReleaseResponse
    if (!data.tag_name) {
      return null
    }

    const assets = (data.assets ?? [])
      .map((asset) => toReleaseAsset(asset.name, asset.browser_download_url, formatMegabytes(asset.size)))
      .filter((asset): asset is ReleaseAssetInfo => asset !== null)

    return {
      version: data.tag_name.replace(/^v/i, ""),
      publishedAt: data.published_at ? data.published_at.slice(0, 10) : null,
      releaseUrl: data.html_url || `https://github.com/${repo}/releases`,
      source: "github",
      notes: summarizeNotes(data.body),
      assets,
    }
  } catch (error) {
    console.warn("release_api_failed", { repo, error: String(error) })
    return null
  }
}

/**
 * Unauthenticated `api.github.com` calls are routinely rate limited on
 * Cloudflare's shared egress IPs (HTTP 403), which would otherwise hide an
 * already published release. Fall back to the public web pages: the tag comes
 * from the `/releases/latest` redirect and the asset list from GitHub's own
 * expanded-assets fragment.
 */
async function fetchReleaseFromWeb(repo: string): Promise<ReleaseSummary | null> {
  try {
    const latestResp = await fetch(`https://github.com/${repo}/releases/latest`, {
      redirect: "manual",
      signal: AbortSignal.timeout(RELEASE_FETCH_TIMEOUT_MS),
      headers: { "User-Agent": RELEASE_USER_AGENT },
    })
    const tag = latestResp.headers.get("location")?.match(/\/releases\/tag\/([^/?#]+)/)?.[1]
    if (!tag) {
      console.warn("release_web_failed", { repo, status: latestResp.status })
      return null
    }
    const decodedTag = decodeURIComponent(tag)

    const assetsResp = await fetch(
      `https://github.com/${repo}/releases/expanded_assets/${encodeURIComponent(decodedTag)}`,
      {
        signal: AbortSignal.timeout(RELEASE_FETCH_TIMEOUT_MS),
        headers: { "User-Agent": RELEASE_USER_AGENT },
      },
    )
    if (!assetsResp.ok) {
      console.warn("release_web_failed", { repo, status: assetsResp.status })
      return null
    }

    const html = await assetsResp.text()
    const assets = parseExpandedAssetsHtml(html)

    return {
      version: decodedTag.replace(/^v/i, ""),
      publishedAt: null,
      releaseUrl: `https://github.com/${repo}/releases/tag/${decodedTag}`,
      source: "github",
      notes: [],
      assets,
    }
  } catch (error) {
    console.warn("release_web_failed", { repo, error: String(error) })
    return null
  }
}

export async function fetchLatestRelease(): Promise<ReleaseSummary> {
  const env = getWorkerEnv()
  const repo = env.GITHUB_REPO || GITHUB_REPO_SLUG

  // One GitHub lookup per colo per TTL instead of three requests per page view.
  // `caches.default` is a Workers extension that the DOM typings do not declare.
  const cache = (globalThis as { caches?: { default?: WorkerCache } }).caches?.default
  const cacheKey = new Request(`${RELEASE_CACHE_NAMESPACE}/releases/${repo}`)
  const cached = await cache?.match(cacheKey)
  if (cached) {
    return (await cached.json()) as ReleaseSummary
  }

  const summary = (await fetchReleaseFromApi(repo)) ?? (await fetchReleaseFromWeb(repo)) ?? buildFallbackRelease(repo)
  if (cache && summary.assets.length > 0) {
    await cache.put(
      cacheKey,
      Response.json(summary, { headers: { "Cache-Control": `public, max-age=${RELEASE_CACHE_TTL_SECONDS}` } }),
    )
  }
  return summary
}
