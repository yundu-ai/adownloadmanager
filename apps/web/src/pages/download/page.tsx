import { ArrowUpRightIcon } from "@phosphor-icons/react/dist/icons/ArrowUpRight"
import { BrowsersIcon } from "@phosphor-icons/react/dist/icons/Browsers"
import { DownloadSimpleIcon } from "@phosphor-icons/react/dist/icons/DownloadSimple"
import { FolderLockIcon } from "@phosphor-icons/react/dist/icons/FolderLock"
import { ShieldCheckIcon } from "@phosphor-icons/react/dist/icons/ShieldCheck"
import { TerminalWindowIcon } from "@phosphor-icons/react/dist/icons/TerminalWindow"
import { Link } from "@tanstack/react-router"
import { startTransition, useEffect, ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import { PageTransition } from "@/components/common/motion/page-transition"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"
import { CodeBlock } from "@/components/ui/code-block"
import { ShineBorder } from "@/components/ui/shine-border"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { ReleaseSummary } from "@/server/releases"
import { downloadActions, downloadSelectors, useDownloadStore } from "@/stores/download"

import { PlatformIcon } from "./platform-icon"

const SUPPORTED_BROWSERS = [
  { name: "Chrome", icon: "/icons/chrome.svg" },
  { name: "Edge", icon: "/icons/microsoft-edge.svg" },
  { name: "Brave", icon: "/icons/brave.svg" },
  { name: "Opera", icon: "/icons/opera.svg" },
  { name: "Firefox", icon: "/icons/firefox.svg" },
] as const

const CLI_BUILD_COMMANDS = `cargo build --release -p adm-desktop -p adm-daemon -p adm-native-host
node extension/build.mjs
cargo run -p adm-desktop`

export function DownloadPage({ release }: { release: ReleaseSummary }) {
  const { t } = useTranslation("download")
  const detectedPlatform = useDownloadStore(downloadSelectors.detectedPlatform)
  const modeFilter = useDownloadStore(downloadSelectors.modeFilter)

  useEffect(() => {
    downloadActions.detectPlatform()
  }, [])

  const recommended = release.assets.find((item) => item.platform === detectedPlatform) ?? release.assets[0]
  const visibleAssets = modeFilter === "portable" ? release.assets.filter((item) => item.portable) : release.assets

  return (
    <PageTransition mode="lateral">
      <div className="flex flex-col gap-12 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]">
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            {release.version ? (
              <Badge variant="secondary" className="font-mono">
                {t("versionLabel")}: v{release.version}
              </Badge>
            ) : null}
            {release.publishedAt ? (
              <time className="font-mono text-xs text-muted-foreground tabular-nums">{release.publishedAt}</time>
            ) : null}
          </div>
          <h1 className="font-display text-[length:var(--text-page)] leading-tight font-semibold tracking-tight">
            {t("title")}
          </h1>
          <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{t("subtitle")}</p>
        </div>

        {recommended ? (
          <Card
            data-recommended-card=""
            className="relative overflow-clip rounded-2xl border-primary/45 bg-[radial-gradient(85%_95%_at_10%_0%,color-mix(in_oklch,var(--primary)_16%,transparent)_0%,transparent_65%),radial-gradient(75%_85%_at_95%_100%,color-mix(in_oklch,var(--status-ok)_14%,transparent)_0%,transparent_65%),var(--card)] shadow-2xl"
          >
            <ShineBorder />
            <CardContent className="grid gap-8 p-[clamp(1.75rem,1.2rem+2.5vw,3.25rem)] lg:grid-cols-[minmax(0,1fr)_auto] lg:items-center">
              <div className="flex flex-col gap-6">
                <div className="flex flex-wrap items-center gap-2.5">
                  <Badge variant="default" className="gap-1.5 font-mono text-xs">
                    <span className="size-1.5 rounded-full bg-primary-foreground" aria-hidden="true" />
                    {t("detectedOs")}
                  </Badge>
                  {release.version ? (
                    <span className="font-mono text-xs text-muted-foreground tabular-nums">
                      v{release.version}
                      {release.publishedAt ? ` · ${release.publishedAt}` : ""}
                    </span>
                  ) : null}
                </div>

                <div className="flex items-start gap-4 sm:items-center">
                  <span className="grid size-14 shrink-0 place-items-center rounded-2xl border border-primary/25 bg-background/70 shadow-sm sm:size-16">
                    <PlatformIcon platform={recommended.platform} className="size-8 sm:size-9" />
                  </span>
                  <div className="flex flex-col gap-1.5">
                    <h2 className="font-display text-[clamp(1.625rem,1.25rem+1.6vw,2.5rem)] leading-tight font-semibold tracking-tight text-foreground">
                      {recommended.label}
                    </h2>
                    <p className="max-w-xl text-sm leading-relaxed text-muted-foreground">{t("recommendedDesc")}</p>
                  </div>
                </div>

                <dl className="grid grid-cols-1 gap-3 border-bs border-border/80 pbs-5 sm:grid-cols-3">
                  <div className="flex flex-col gap-1 rounded-lg border border-border/70 bg-background/45 px-3.5 py-2.5">
                    <dt className="font-mono text-[11px] text-muted-foreground uppercase">{t("metaFilename")}</dt>
                    <dd className="truncate font-mono text-xs font-medium text-foreground">{recommended.filename}</dd>
                  </div>
                  <div className="flex flex-col gap-1 rounded-lg border border-border/70 bg-background/45 px-3.5 py-2.5">
                    <dt className="font-mono text-[11px] text-muted-foreground uppercase">{t("metaFormat")}</dt>
                    <dd className="font-mono text-xs font-medium text-foreground">{recommended.format}</dd>
                  </div>
                  <div className="flex flex-col gap-1 rounded-lg border border-border/70 bg-background/45 px-3.5 py-2.5">
                    <dt className="font-mono text-[11px] text-muted-foreground uppercase">{t("metaSize")}</dt>
                    <dd className="font-mono text-xs font-medium text-foreground tabular-nums">
                      {recommended.sizeLabel}
                    </dd>
                  </div>
                </dl>
              </div>

              <div className="flex flex-col gap-3 lg:min-w-72">
                <Button
                  size="lg"
                  className="h-14 px-7 text-base font-semibold shadow-lg"
                  render={<a href={recommended.downloadUrl} target="_blank" rel="noreferrer" />}
                  nativeButton={false}
                >
                  <DownloadSimpleIcon className="size-5" weight="bold" data-icon="inline-start" />
                  <span>
                    {t("downloadAction")} v{release.version} ({recommended.format})
                  </span>
                </Button>

                <Button
                  variant="outline"
                  size="lg"
                  className="h-11"
                  render={<a href={release.releaseUrl} target="_blank" rel="noreferrer" />}
                  nativeButton={false}
                >
                  {t("githubRelease")}
                  <ArrowUpRightIcon data-icon="inline-end" />
                </Button>

                <p className="flex items-center justify-center gap-1.5 text-center font-mono text-[11px] text-muted-foreground lg:justify-start lg:text-start">
                  <ShieldCheckIcon className="size-3.5 shrink-0 text-primary" weight="duotone" />
                  <span>{t("recommendedTrust")}</span>
                </p>
              </div>
            </CardContent>
          </Card>
        ) : null}

        {release.assets.length === 0 ? (
          <Card className="border-dashed">
            <CardHeader className="flex flex-col gap-2">
              <CardTitle className="flex items-center gap-2 text-lg">
                <DownloadSimpleIcon className="size-5 text-primary" weight="duotone" />
                {t("noReleaseTitle")}
              </CardTitle>
              <CardDescription className="max-w-2xl text-sm leading-relaxed">{t("noReleaseDesc")}</CardDescription>
            </CardHeader>
            <CardFooter>
              <Button render={<a href={release.releaseUrl} target="_blank" rel="noreferrer" />} nativeButton={false}>
                {t("githubRelease")}
                <ArrowUpRightIcon data-icon="inline-end" />
              </Button>
            </CardFooter>
          </Card>
        ) : (
          <section className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <h2 className="text-lg font-semibold">{t("allPackagesTitle")}</h2>
              <ToggleGroup
                value={[modeFilter]}
                onValueChange={(next) => {
                  const first = next[0]
                  if (first === "all" || first === "portable") {
                    startTransition(() => {
                      downloadActions.setModeFilter(first)
                    })
                  }
                }}
                variant="outline"
                size="sm"
              >
                <ToggleGroupItem value="all">{t("installerTab")}</ToggleGroupItem>
                <ToggleGroupItem value="portable">{t("portableTab")}</ToggleGroupItem>
              </ToggleGroup>
            </div>

            <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,22rem),1fr))] gap-4">
              {visibleAssets.map((asset) => (
                <ViewTransition key={asset.filename}>
                  <a
                    href={asset.downloadUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="group block no-underline active:scale-[0.99] motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]"
                  >
                    <Card className="flex h-full flex-col justify-between motion-safe:transition-[border-color] motion-safe:duration-150 group-hover:ring-primary/60">
                      <CardHeader className="flex flex-col gap-1.5">
                        <div className="flex items-center justify-between gap-2">
                          <CardTitle className="flex items-center gap-2 text-sm">
                            <PlatformIcon platform={asset.platform} />
                            <span className="truncate">{asset.label}</span>
                          </CardTitle>
                          <Badge variant="secondary" className="shrink-0 font-mono text-xs">
                            {asset.format}
                          </Badge>
                        </div>
                        <CardDescription className="truncate font-mono text-xs">{asset.filename}</CardDescription>
                      </CardHeader>
                      <CardFooter className="flex items-center justify-between text-xs">
                        <span className="font-mono text-muted-foreground tabular-nums">{asset.sizeLabel}</span>
                        <span className="inline-flex items-center gap-1 font-medium text-primary">
                          <DownloadSimpleIcon className="size-3.5" />
                          {t("downloadAction")}
                        </span>
                      </CardFooter>
                    </Card>
                  </a>
                </ViewTransition>
              ))}
            </div>

            <ViewTransition>
              <Alert>
                <FolderLockIcon weight="duotone" className="text-primary" />
                <AlertTitle>{t("portableTitle")}</AlertTitle>
                <AlertDescription>{t("portableHint")}</AlertDescription>
              </Alert>
            </ViewTransition>
          </section>
        )}

        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,24rem),1fr))] gap-6">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-base">
                <BrowsersIcon className="size-4 text-primary" weight="duotone" />
                {t("extTitle")}
              </CardTitle>
              <CardDescription>{t("extDesc")}</CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-4">
              <div className="flex flex-wrap gap-2">
                {SUPPORTED_BROWSERS.map((browser) => (
                  <Badge
                    key={browser.name}
                    variant="secondary"
                    className="h-8 gap-2 border border-border/80 bg-background/55 px-3 text-xs font-medium"
                  >
                    <img
                      src={browser.icon}
                      alt=""
                      width={16}
                      height={16}
                      className="size-4 shrink-0 object-contain"
                    />
                    <span>{browser.name}</span>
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
                  {t("extGuideCta")}
                  <ArrowUpRightIcon data-icon="inline-end" />
                </Button>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-base">
                <TerminalWindowIcon className="size-4 text-primary" weight="duotone" />
                {t("cliTitle")}
              </CardTitle>
              <CardDescription>
                {t("verifyTitle")}: {t("verifyDesc")}
              </CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-3">
              <CodeBlock code={CLI_BUILD_COMMANDS} language="bash" />
              <div className="flex items-center gap-2 text-xs text-muted-foreground">
                <ShieldCheckIcon className="size-4 shrink-0 text-primary" weight="duotone" />
                <span>{t("checksumNote")}</span>
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </PageTransition>
  )
}
