import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { BookOpenIcon } from "@phosphor-icons/react/dist/icons/BookOpen"
import { ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import { PageTransition } from "@/components/common/motion/page-transition"
import { TransitionLink } from "@/components/common/motion/transition-link"
import { Badge } from "@/components/ui/badge"
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"
import { DOC_PAGES } from "@/lib/docs/content"
import { useLocale } from "@/lib/i18n/context"

export function DocsIndexPage() {
  const { t } = useTranslation("docs")
  const { locale } = useLocale()

  return (
    <PageTransition mode="directional">
      <div className="flex flex-col gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]">
        <div className="flex flex-col gap-2">
          <h1 className="font-display text-[length:var(--text-page)] leading-tight font-semibold tracking-tight">
            {t("title")}
          </h1>
          <p className="text-sm text-muted-foreground">{t("subtitle")}</p>
        </div>

        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,24rem),1fr))] gap-4">
          {DOC_PAGES.map((doc) => (
            <TransitionLink
              key={doc.slug}
              to="/docs/$slug"
              params={{ slug: doc.slug }}
              transitionType="nav-forward"
              className="group block no-underline active:scale-[0.99] motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]"
            >
              <Card className="flex h-full flex-col justify-between motion-safe:transition-[box-shadow,border-color] motion-safe:duration-150 group-hover:ring-primary/60">
                <CardHeader className="flex flex-col gap-2">
                  <div>
                    <Badge variant="secondary" className="font-mono text-xs">
                      <BookOpenIcon data-icon="inline-start" weight="duotone" />
                      /docs/{doc.slug}
                    </Badge>
                  </div>
                  <ViewTransition name={`doc-title-${doc.slug}`} share="text-morph" default="none">
                    <CardTitle className="text-lg group-hover:text-primary">{doc.title[locale]}</CardTitle>
                  </ViewTransition>
                  <CardDescription className="text-sm leading-relaxed">{doc.summary[locale]}</CardDescription>
                </CardHeader>
                <CardFooter className="text-xs font-medium text-primary">
                  <span className="inline-flex items-center gap-1.5">
                    {t("readGuide")}
                    <ArrowRightIcon className="size-3.5 motion-safe:transition-transform motion-safe:duration-150 group-hover:translate-x-0.5" />
                  </span>
                </CardFooter>
              </Card>
            </TransitionLink>
          ))}
        </div>
      </div>
    </PageTransition>
  )
}
