import { Link } from "@tanstack/react-router"
import { useTranslation } from "react-i18next"

import { Button } from "@/components/ui/button"

export function NotFoundView() {
  const { t } = useTranslation("common")

  return (
    <div className="flex min-h-[60svh] flex-col items-center justify-center gap-4 py-20 text-center">
      <span className="font-mono text-xs text-muted-foreground">404</span>
      <h1 className="text-[length:var(--text-page)] font-semibold tracking-tight">{t("notFound.title")}</h1>
      <p className="max-w-md text-sm leading-relaxed text-muted-foreground">{t("notFound.description")}</p>
      <div className="flex flex-wrap justify-center gap-3 pbs-2">
        <Button render={<Link to="/" />} nativeButton={false}>
          {t("notFound.backHome")}
        </Button>
        <Button variant="outline" render={<Link to="/plugins" />} nativeButton={false}>
          {t("notFound.browseHub")}
        </Button>
      </div>
    </div>
  )
}
