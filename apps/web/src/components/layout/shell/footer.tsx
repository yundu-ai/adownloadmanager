import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { GithubLogoIcon } from "@phosphor-icons/react/dist/icons/GithubLogo"
import { Link } from "@tanstack/react-router"
import { useTranslation } from "react-i18next"

import { BrandLogo } from "@/components/common/brand/logo"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { GITHUB_REPO_SLUG } from "@adm/plugin-contract/site"

const GITHUB_REPO_URL = `https://github.com/${GITHUB_REPO_SLUG}`
const GITHUB_RELEASES_URL = `${GITHUB_REPO_URL}/releases`

export function Footer({ isHome }: { isHome: boolean }) {
  const { t } = useTranslation("common")

  const footerLinkClass =
    "text-sm text-muted-foreground hover:text-foreground motion-safe:transition-colors motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]"

  return (
    <footer
      id="contact"
      aria-labelledby={isHome ? "close-h" : undefined}
      className="content-grid border-bs border-border bg-background pbs-[var(--space-section)] pbe-10"
    >
      <div className="flex flex-col gap-12">
        {isHome ? (
          <div className="flex flex-col items-start justify-between gap-6 rounded-2xl border border-border bg-card p-[clamp(1.5rem,1rem+2vw,3rem)] md:flex-row md:items-center">
            <div className="flex max-w-xl flex-col gap-2">
              <h2
                id="close-h"
                className="text-[length:var(--text-section)] font-semibold tracking-tight text-foreground"
              >
                {t("footer.closeTitle")}
              </h2>
              <p className="text-sm leading-relaxed text-muted-foreground">{t("footer.closeLead")}</p>
            </div>
            <Button size="lg" className="h-11 px-6" render={<Link to="/download" />} nativeButton={false}>
              {t("nav.primaryAction")}
              <ArrowRightIcon data-icon="inline-end" />
            </Button>
          </div>
        ) : null}

        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,10.5rem),1fr))] gap-8">
          <div className="flex flex-col gap-3 sm:col-span-2">
            <Link to="/" className="inline-flex w-fit items-center">
              <BrandLogo variant="lockup" interactive className="h-6" />
            </Link>
            <p className="max-w-xs text-sm leading-relaxed text-muted-foreground">{t("footer.lede")}</p>
          </div>

          <div className="flex flex-col gap-3">
            <h3 className="font-mono text-xs font-medium tracking-wider text-foreground uppercase">
              {t("footer.product")}
            </h3>
            <ul className="flex flex-col gap-2">
              <li>
                <a href={isHome ? "#workbench" : "/#workbench"} className={footerLinkClass}>
                  {t("nav.menuWorkbench")}
                </a>
              </li>
              <li>
                <a href={isHome ? "#architecture" : "/#architecture"} className={footerLinkClass}>
                  {t("nav.menuSegments")}
                </a>
              </li>
              <li>
                <a href={isHome ? "#statement" : "/#statement"} className={footerLinkClass}>
                  {t("nav.menuMedia")}
                </a>
              </li>
            </ul>
          </div>

          <div className="flex flex-col gap-3">
            <h3 className="font-mono text-xs font-medium tracking-wider text-foreground uppercase">
              {t("footer.ecosystem")}
            </h3>
            <ul className="flex flex-col gap-2">
              <li>
                <Link to="/plugins" className={footerLinkClass}>
                  {t("nav.menuHub")}
                </Link>
              </li>
              <li>
                <Link to="/submit" className={footerLinkClass}>
                  {t("nav.submit")}
                </Link>
              </li>
              <li>
                <Link to="/docs/$slug" params={{ slug: "plugin-authoring" }} className={footerLinkClass}>
                  {t("footer.pluginSdk")}
                </Link>
              </li>
            </ul>
          </div>

          <div className="flex flex-col gap-3">
            <h3 className="font-mono text-xs font-medium tracking-wider text-foreground uppercase">
              {t("footer.platform")}
            </h3>
            <ul className="flex flex-col gap-2">
              <li>
                <Link to="/download" className={footerLinkClass}>
                  {t("nav.download")}
                </Link>
              </li>
              <li>
                <Link to="/docs/$slug" params={{ slug: "portable-mode" }} className={footerLinkClass}>
                  {t("nav.menuPortable")}
                </Link>
              </li>
              <li>
                <Link to="/docs/$slug" params={{ slug: "browser-extension" }} className={footerLinkClass}>
                  {t("nav.menuExtension")}
                </Link>
              </li>
              <li>
                <a href={GITHUB_REPO_URL} target="_blank" rel="noreferrer" className={footerLinkClass}>
                  {t("footer.github")}
                </a>
              </li>
              <li>
                <a href={GITHUB_RELEASES_URL} target="_blank" rel="noreferrer" className={footerLinkClass}>
                  {t("footer.releases")}
                </a>
              </li>
            </ul>
          </div>

          <div className="flex flex-col gap-3">
            <h3 className="font-mono text-xs font-medium tracking-wider text-foreground uppercase">
              {t("footer.contracts")}
            </h3>
            <ul className="flex flex-col gap-2 font-mono">
              <li>
                <a href="/schemas/plugin/manifest.schema.json" className={footerLinkClass}>
                  manifest.schema.json
                </a>
              </li>
              <li>
                <a href="/api/v1/registry.json" className={footerLinkClass}>
                  registry.json
                </a>
              </li>
              <li>
                <a href="/api/health" className={footerLinkClass}>
                  api/health
                </a>
              </li>
            </ul>
          </div>
        </div>

        <Separator />

        <div className="flex flex-wrap items-center justify-between gap-4 text-xs text-muted-foreground">
          <div className="flex flex-wrap items-center gap-4">
            <span className="font-mono">&copy; 2026 ADM Contributors · MIT License</span>
            <a
              href={GITHUB_REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 font-mono text-muted-foreground hover:text-foreground motion-safe:transition-colors motion-safe:duration-150"
            >
              <GithubLogoIcon className="size-3.5" />
              <span>{GITHUB_REPO_SLUG}</span>
            </a>
          </div>
          <span>{t("footer.trademarks")}</span>
        </div>
      </div>
    </footer>
  )
}
