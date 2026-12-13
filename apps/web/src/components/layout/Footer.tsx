import { Link } from "@tanstack/react-router"

import { useI18n } from "../../lib/i18n/context"

export function Footer() {
  const { t } = useI18n()

  return (
    <footer className="border-t border-border bg-background">
      <div className="arch-frame arch-crosshair mx-auto max-w-[1320px] px-6 py-16 sm:px-10">
        <div className="grid gap-10 sm:grid-cols-2 lg:grid-cols-12">
          <div className="flex flex-col gap-3 lg:col-span-5">
            <div className="flex items-center gap-2.5">
              <img src="/favicon.svg" alt="ADM" className="size-5 rounded-xs" />
              <span className="text-sm font-medium text-foreground">ADM</span>
              <span className="font-mono text-xs text-muted-foreground">v0.1.0</span>
            </div>
            <p className="max-w-xs text-xs leading-relaxed text-muted-foreground">
              {t.footer.lede} MIT License. Product names and logos are trademarks of their owners.
            </p>
          </div>

          <div className="flex flex-col gap-2.5 text-xs text-muted-foreground lg:col-span-2">
            <Link to="/" className="transition-colors hover:text-foreground">
              {t.nav.engine}
            </Link>
            <Link to="/plugins" className="transition-colors hover:text-foreground">
              ADM Plugin Hub
            </Link>
            <Link to="/download" className="transition-colors hover:text-foreground">
              {t.nav.download}
            </Link>
            <Link to="/docs" className="transition-colors hover:text-foreground">
              {t.nav.docs}
            </Link>
          </div>

          <div className="flex flex-col gap-2.5 text-xs text-muted-foreground lg:col-span-2">
            <Link to="/submit" className="transition-colors hover:text-foreground">
              {t.nav.submit}
            </Link>
            <Link
              to="/docs/$slug"
              params={{ slug: "portable-mode" }}
              className="transition-colors hover:text-foreground"
            >
              {t.nav.menuPortable}
            </Link>
            <Link
              to="/docs/$slug"
              params={{ slug: "browser-extension" }}
              className="transition-colors hover:text-foreground"
            >
              {t.nav.menuExtension}
            </Link>
            <Link
              to="/docs/$slug"
              params={{ slug: "plugin-authoring" }}
              className="transition-colors hover:text-foreground"
            >
              {t.footer.pluginSdk}
            </Link>
          </div>

          <div className="flex flex-col gap-2.5 font-mono text-xs text-muted-foreground lg:col-span-3">
            <a
              href="/schemas/plugin/manifest.schema.json"
              className="transition-colors hover:text-foreground"
            >
              /schemas/plugin/manifest.schema.json
            </a>
            <a href="/api/v1/registry.json" className="transition-colors hover:text-foreground">
              /api/v1/registry.json
            </a>
            <a href="/api/health" className="transition-colors hover:text-foreground">
              /api/health
            </a>
          </div>
        </div>

        <div className="mt-14 flex flex-col justify-between gap-2 border-t border-border pt-6 font-mono text-[11px] text-muted-foreground sm:flex-row">
          <span>&copy; 2026 ADM Contributors</span>
          <span>9 Rust Crates · Cloudflare Workers + D1 + R2</span>
        </div>
      </div>
    </footer>
  )
}
