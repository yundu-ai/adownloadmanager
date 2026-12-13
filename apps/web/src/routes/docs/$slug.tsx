import { createFileRoute, Link, notFound } from "@tanstack/react-router"

import { Badge } from "../../components/ui/badge"
import { Button } from "../../components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../../components/ui/card"
import { Separator } from "../../components/ui/separator"
import { DOC_PAGES, findDocPage } from "../../lib/docs/content"
import { useI18n } from "../../lib/i18n/context"

export const Route = createFileRoute("/docs/$slug")({
  loader: ({ params }) => {
    const page = findDocPage(params.slug)
    if (!page) {
      throw notFound()
    }
    return { slug: page.slug }
  },
  component: DocDetailPage,
})

function DocDetailPage() {
  const { slug } = Route.useLoaderData()
  const { locale, t } = useI18n()
  const page = findDocPage(slug)

  if (!page) {
    return null
  }

  return (
    <div className="arch-frame mx-auto grid max-w-[1320px] gap-8 px-6 py-14 sm:px-10 lg:grid-cols-12">
      <aside className="lg:col-span-3">
        <Card className="sticky top-20">
          <CardHeader className="pb-3">
            <CardTitle className="text-xs font-medium text-muted-foreground">{t.docs.tocTitle}</CardTitle>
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

      <Card className="lg:col-span-9">
        <CardHeader className="flex flex-col gap-2">
          <div>
            <Badge variant="secondary" className="font-mono text-xs">
              /docs/{page.slug}
            </Badge>
          </div>
          <CardTitle className="text-2xl sm:text-3xl">{page.title[locale]}</CardTitle>
          <CardDescription className="text-sm">{page.summary[locale]}</CardDescription>
        </CardHeader>
        <Separator />
        <CardContent className="flex flex-col gap-8 pt-6">
          {page.sections[locale].map((section) => (
            <section key={section.heading} className="flex flex-col gap-3">
              <h2 className="text-lg font-semibold text-foreground">{section.heading}</h2>
              {section.paragraphs.map((para) => (
                <p key={para} className="text-sm leading-relaxed text-muted-foreground">
                  {para}
                </p>
              ))}
              {section.code ? (
                <pre className="overflow-x-auto rounded-lg border border-terminal-border bg-terminal p-4 font-mono text-xs leading-relaxed text-terminal-foreground">
                  <code>{section.code.content}</code>
                </pre>
              ) : null}
            </section>
          ))}
        </CardContent>
      </Card>
    </div>
  )
}
