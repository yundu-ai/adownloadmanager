import { Link } from "@tanstack/react-router"
import { ViewTransition } from "react"
import { useTranslation } from "react-i18next"

import { PageTransition } from "@/components/common/motion/page-transition"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { CodeBlock } from "@/components/ui/code-block"
import { Separator } from "@/components/ui/separator"
import { DOC_PAGES, findDocPage } from "@/lib/docs/content"
import { useLocale } from "@/lib/i18n/context"

export function DocDetailPage({ slug }: { slug: string }) {
  const { t } = useTranslation("docs")
  const { locale } = useLocale()
  const page = findDocPage(slug)

  if (!page) {
    return null
  }

  return (
    <PageTransition mode="directional">
      <div className="flex flex-wrap items-start gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]">
        <aside className="sticky inset-bs-20 basis-64 grow self-start [view-transition-name:docs-toc]">
          <Card>
            <CardHeader className="pbe-3">
              <CardTitle className="text-xs font-medium text-muted-foreground">{t("tocTitle")}</CardTitle>
            </CardHeader>
            <CardContent className="flex flex-col gap-1">
              {DOC_PAGES.map((item) => (
                <Button
                  key={item.slug}
                  variant={item.slug === slug ? "secondary" : "ghost"}
                  size="sm"
                  className="justify-start"
                  render={<Link to="/docs/$slug" params={{ slug: item.slug }} />}
                  nativeButton={false}
                >
                  {item.title[locale]}
                </Button>
              ))}
            </CardContent>
          </Card>
        </aside>

        <Card className="basis-0 grow-[999] [min-inline-size:min(100%,62%)]">
          <CardHeader className="flex flex-col gap-2">
            <div>
              <Badge variant="secondary" className="font-mono text-xs">
                /docs/{page.slug}
              </Badge>
            </div>
            <ViewTransition name={`doc-title-${page.slug}`} share="text-morph" default="none">
              <CardTitle className="font-display text-[length:var(--text-page)] leading-tight">{page.title[locale]}</CardTitle>
            </ViewTransition>
            <CardDescription className="text-sm">{page.summary[locale]}</CardDescription>
          </CardHeader>
          <Separator />
          <CardContent className="flex flex-col gap-8 pbs-6">
            {page.sections[locale].map((section) => (
              <section key={section.heading} className="flex flex-col gap-3">
                <h2 className="text-lg font-semibold text-foreground">{section.heading}</h2>
                {section.paragraphs.map((para) => (
                  <p key={para} className="text-sm leading-relaxed text-muted-foreground">
                    {para}
                  </p>
                ))}
                {section.code ? (
                  <CodeBlock code={section.code.content} language={section.code.language} />
                ) : null}
              </section>
            ))}
          </CardContent>
        </Card>
      </div>
    </PageTransition>
  )
}
