import { ArrowRightIcon, BookOpenIcon } from "@phosphor-icons/react"
import { createFileRoute, Link } from "@tanstack/react-router"

import { Badge } from "../../components/ui/badge"
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from "../../components/ui/card"
import { DOC_PAGES } from "../../lib/docs/content"
import { useI18n } from "../../lib/i18n/context"

export const Route = createFileRoute("/docs/")({
  head: () => ({
    meta: [{ title: "Documentation — ADM" }],
  }),
  component: DocsIndexPage,
})

function DocsIndexPage() {
  const { locale, t } = useI18n()

  return (
    <div className="arch-frame mx-auto flex max-w-[1320px] flex-col gap-8 px-6 py-14 sm:px-10">
      <div className="flex flex-col gap-2">
        <h1 className="text-3xl font-semibold tracking-tight">{t.docs.title}</h1>
        <p className="text-sm text-muted-foreground">{t.docs.subtitle}</p>
      </div>

      <div className="grid gap-4 sm:grid-cols-2">
        {DOC_PAGES.map((doc) => (
          <Link key={doc.slug} to="/docs/$slug" params={{ slug: doc.slug }} className="group block no-underline">
            <Card className="flex h-full flex-col justify-between transition-colors group-hover:border-primary/60">
              <CardHeader className="flex flex-col gap-2">
                <div>
                  <Badge variant="secondary" className="font-mono text-xs">
                    <BookOpenIcon data-icon="inline-start" weight="duotone" />
                    /docs/{doc.slug}
                  </Badge>
                </div>
                <CardTitle className="text-lg group-hover:text-primary">{doc.title[locale]}</CardTitle>
                <CardDescription className="text-sm leading-relaxed">{doc.summary[locale]}</CardDescription>
              </CardHeader>
              <CardFooter className="text-xs font-medium text-primary">
                <span className="inline-flex items-center gap-1.5">
                  {locale === "zh-CN" ? "阅读文档" : "Read guide"}
                  <ArrowRightIcon className="size-3.5 transition-transform group-hover:translate-x-0.5" />
                </span>
              </CardFooter>
            </Card>
          </Link>
        ))}
      </div>
    </div>
  )
}
