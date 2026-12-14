import { createFileRoute, notFound } from "@tanstack/react-router"

import { findDocPage } from "@/lib/docs/content"
import { ensureI18nNamespaces } from "@/lib/i18n"
import { DocDetailPage } from "@/pages/docs/detail-page"

export const Route = createFileRoute("/docs/$slug")({
  loader: async ({ params, context }) => {
    const page = findDocPage(params.slug)
    if (!page) {
      throw notFound()
    }
    await ensureI18nNamespaces(context.i18n, context.locale, ["docs"])
    return { slug: page.slug }
  },
  component: DocDetailRoute,
})

function DocDetailRoute() {
  const { slug } = Route.useLoaderData()
  return <DocDetailPage slug={slug} />
}
