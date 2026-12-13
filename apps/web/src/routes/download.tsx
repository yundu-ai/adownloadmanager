import {
  AppleLogoIcon,
  ArrowUpRightIcon,
  BrowsersIcon,
  CheckIcon,
  DownloadSimpleIcon,
  FolderLockIcon,
  LinuxLogoIcon,
  ShieldCheckIcon,
  TerminalWindowIcon,
  WindowsLogoIcon,
} from "@phosphor-icons/react"
import { createFileRoute, Link } from "@tanstack/react-router"
import { useState, useSyncExternalStore } from "react"

import { Alert, AlertDescription, AlertTitle } from "../components/ui/alert"
import { Badge } from "../components/ui/badge"
import { Button } from "../components/ui/button"
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "../components/ui/card"
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group"
import { useI18n } from "../lib/i18n/context"
import { getLatestReleaseFn } from "../lib/server/fns"
import type { ReleaseAssetInfo } from "../lib/server/releases"

export const Route = createFileRoute("/download")({
  loader: async () => {
    const release = await getLatestReleaseFn()
    return { release }
  },
  head: () => ({
    meta: [{ title: "Download ADM — Cross-Platform Installers & Portable Mode" }],
  }),
  component: DownloadPage,
})

function detectRecommendedPlatform(): ReleaseAssetInfo["platform"] {
  if (typeof navigator === "undefined") {
    return "macos-arm64"
  }
  const ua = navigator.userAgent.toLowerCase()
  if (ua.includes("win")) {
    return "windows-x64"
  }
  if (ua.includes("linux")) {
    return "linux-deb"
  }
  return "macos-arm64"
}

function subscribeNoop(): () => void {
  return () => {}
}

function getServerPlatform(): ReleaseAssetInfo["platform"] {
  return "macos-arm64"
}

function PlatformIcon({ platform }: { platform: ReleaseAssetInfo["platform"] }) {
  if (platform.startsWith("macos")) {
    return <AppleLogoIcon className="size-4 text-primary" weight="duotone" />
  }
  if (platform.startsWith("windows") || platform === "portable") {
    return <WindowsLogoIcon className="size-4 text-primary" weight="duotone" />
  }
  return <LinuxLogoIcon className="size-4 text-primary" weight="duotone" />
}

function DownloadPage() {
  const { release } = Route.useLoaderData()
  const { locale, t } = useI18n()
  const detectedPlatform = useSyncExternalStore(subscribeNoop, detectRecommendedPlatform, getServerPlatform)
  const [modeFilter, setModeFilter] = useState<"all" | "portable">("all")

  const recommended = release.assets.find((item) => item.platform === detectedPlatform) ?? release.assets[0]
  const visibleAssets = modeFilter === "portable" ? release.assets.filter((item) => item.portable) : release.assets

  return (
    <div className="arch-frame mx-auto flex max-w-[1320px] flex-col gap-10 px-6 py-14 sm:px-10">
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {release.version ? (
            <Badge variant="secondary" className="font-mono">
              {t.download.versionLabel}: v{release.version}
            </Badge>
          ) : null}
          {release.publishedAt ? (
            <span className="font-mono text-xs text-muted-foreground">{release.publishedAt}</span>
          ) : null}
        </div>
        <h1 className="text-3xl font-semibold tracking-tight">{t.download.title}</h1>
        <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{t.download.subtitle}</p>
      </div>

      {recommended ? (
        <Card className="border-primary/40">
          <CardHeader className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
            <div className="flex flex-col gap-1.5">
              <span className="text-xs font-medium text-primary">{t.download.detectedOs}</span>
              <CardTitle className="flex items-center gap-2 text-xl">
                <PlatformIcon platform={recommended.platform} />
                {recommended.label}
              </CardTitle>
              <CardDescription className="font-mono text-xs">
                {recommended.filename} · {recommended.format} · {recommended.sizeLabel}
              </CardDescription>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <Button
                size="lg"
                render={<a href={recommended.downloadUrl} target="_blank" rel="noreferrer" />}
                nativeButton={false}
              >
                <DownloadSimpleIcon data-icon="inline-start" />v{release.version} ({recommended.format})
              </Button>
              <Button
                variant="outline"
                size="lg"
                render={<a href={release.releaseUrl} target="_blank" rel="noreferrer" />}
                nativeButton={false}
              >
                {t.download.githubRelease}
                <ArrowUpRightIcon data-icon="inline-end" />
              </Button>
            </div>
          </CardHeader>
        </Card>
      ) : null}

      {release.assets.length === 0 ? (
        <Card className="border-dashed">
          <CardHeader className="flex flex-col gap-2">
            <CardTitle className="flex items-center gap-2 text-lg">
              <DownloadSimpleIcon className="size-5 text-primary" weight="duotone" />
              {t.download.noReleaseTitle}
            </CardTitle>
            <CardDescription className="max-w-2xl text-sm leading-relaxed">{t.download.noReleaseDesc}</CardDescription>
          </CardHeader>
          <CardFooter>
            <Button render={<a href={release.releaseUrl} target="_blank" rel="noreferrer" />} nativeButton={false}>
              {t.download.githubRelease}
              <ArrowUpRightIcon data-icon="inline-end" />
            </Button>
          </CardFooter>
        </Card>
      ) : (
        <section className="flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-lg font-semibold">{t.download.allPackagesTitle}</h2>
            <ToggleGroup
              value={[modeFilter]}
              onValueChange={(next) => {
                const first = next[0]
                if (first === "all" || first === "portable") {
                  setModeFilter(first)
                }
              }}
              variant="outline"
              size="sm"
            >
              <ToggleGroupItem value="all">{t.download.installerTab}</ToggleGroupItem>
              <ToggleGroupItem value="portable">{t.download.portableTab}</ToggleGroupItem>
            </ToggleGroup>
          </div>

          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            {visibleAssets.map((asset) => (
              <a
                key={asset.filename}
                href={asset.downloadUrl}
                target="_blank"
                rel="noreferrer"
                className="group block no-underline"
              >
                <Card className="flex h-full flex-col justify-between transition-colors group-hover:border-primary/60">
                  <CardHeader className="flex flex-col gap-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <CardTitle className="flex items-center gap-2 text-sm">
                        <PlatformIcon platform={asset.platform} />
                        {asset.label}
                      </CardTitle>
                      <Badge variant="secondary" className="font-mono text-xs">
                        {asset.format}
                      </Badge>
                    </div>
                    <CardDescription className="truncate font-mono text-xs">{asset.filename}</CardDescription>
                  </CardHeader>
                  <CardFooter className="flex items-center justify-between text-xs">
                    <span className="font-mono text-muted-foreground tabular-nums">{asset.sizeLabel}</span>
                    <span className="inline-flex items-center gap-1 font-medium text-primary">
                      <DownloadSimpleIcon className="size-3.5" />
                      Download
                    </span>
                  </CardFooter>
                </Card>
              </a>
            ))}
          </div>

          <Alert>
            <FolderLockIcon weight="duotone" className="text-primary" />
            <AlertTitle>Portable Mode</AlertTitle>
            <AlertDescription>{t.download.portableHint}</AlertDescription>
          </Alert>
        </section>
      )}

      <div className="grid gap-6 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <BrowsersIcon className="size-4 text-primary" weight="duotone" />
              {t.download.extTitle}
            </CardTitle>
            <CardDescription>{t.download.extDesc}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <div className="flex flex-wrap gap-2">
              {["Chrome", "Edge", "Brave", "Opera", "Firefox"].map((browser) => (
                <Badge key={browser} variant="secondary">
                  <CheckIcon data-icon="inline-start" weight="bold" />
                  {browser}
                </Badge>
              ))}
            </div>
            <div>
              <Button
                variant="link"
                className="px-0"
                render={<Link to="/docs/$slug" params={{ slug: "browser-extension" }} />}
                nativeButton={false}
              >
                {locale === "zh-CN"
                  ? "查看扩展安装与 Native Messaging 注册指南"
                  : "Read extension & Native Messaging setup guide"}
                <ArrowUpRightIcon data-icon="inline-end" />
              </Button>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <TerminalWindowIcon className="size-4 text-primary" weight="duotone" />
              {t.download.cliTitle}
            </CardTitle>
            <CardDescription>
              {t.download.verifyTitle}: {t.download.verifyDesc}
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <pre className="overflow-x-auto rounded-lg border border-terminal-border bg-terminal p-3.5 font-mono text-xs leading-relaxed text-terminal-foreground">
              <code>{`cargo build --release -p adm-desktop -p adm-daemon -p adm-native-host
node extension/build.mjs
cargo run -p adm-desktop`}</code>
            </pre>
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <ShieldCheckIcon className="size-4 shrink-0 text-primary" weight="duotone" />
              <span>SHA256SUMS.txt published on every GitHub Release.</span>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
