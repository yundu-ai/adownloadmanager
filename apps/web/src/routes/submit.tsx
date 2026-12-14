import { createFileRoute } from "@tanstack/react-router"
import { z } from "zod"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { getDeveloperDashboardFn } from "@/server/fns"
import { SubmitPluginPage } from "@/pages/submit/page"
import { SubmitPendingView } from "@/pages/submit/pending-view"

const submitSearchSchema = z.object({
  auth_error: z.string().optional().catch(undefined),
})

export const Route = createFileRoute("/submit")({
  validateSearch: (search) => submitSearchSchema.parse(search),
  loader: async ({ context }) => {
    const [dashboard] = await Promise.all([
      getDeveloperDashboardFn(),
      ensureI18nNamespaces(context.i18n, context.locale, ["submit", "plugins"]),
    ])
    return dashboard
  },
  head: () => ({
    meta: [{ title: "Publish Plugin — ADM Plugin Hub" }],
  }),
  pendingComponent: SubmitPendingView,
  component: SubmitRoute,
})

function SubmitRoute() {
  const data = Route.useLoaderData()
  const { auth_error: authError } = Route.useSearch()
  return <SubmitPluginPage data={data} authError={authError} />
}
