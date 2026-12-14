import { createFileRoute } from "@tanstack/react-router"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { DocsIndexPage } from "@/pages/docs/page"

export const Route = createFileRoute("/docs/")({
  loader: async ({ context }) => {
    await ensureI18nNamespaces(context.i18n, context.locale, ["docs"])
    return {}
  },
  head: () => ({
    meta: [{ title: "Documentation — ADM" }],
  }),
  component: DocsIndexPage,
})
