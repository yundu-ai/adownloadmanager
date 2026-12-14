import { createFileRoute, notFound } from "@tanstack/react-router"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { getPluginDetailFn } from "@/server/fns"
import { PluginDetailPage } from "@/pages/plugins/detail-page"
import { DetailPendingView } from "@/pages/plugins/detail-pending-view"

export const Route = createFileRoute("/plugins/$pluginId")({
  loader: async ({ params, context }) => {
    const [detail] = await Promise.all([
      getPluginDetailFn({ data: { pluginId: params.pluginId } }),
      ensureI18nNamespaces(context.i18n, context.locale, ["plugins"]),
    ])
    if (!detail) {
      throw notFound()
    }
    return { detail }
  },
  head: ({ loaderData }) => ({
    meta: [
      {
        title: loaderData
          ? `${loaderData.detail.plugin.name} (${loaderData.detail.plugin.id}) — ADM Plugin Hub`
          : "Plugin Detail — ADM Plugin Hub",
      },
    ],
  }),
  pendingComponent: DetailPendingView,
  component: PluginDetailRoute,
})

function PluginDetailRoute() {
  const { detail } = Route.useLoaderData()
  return <PluginDetailPage detail={detail} />
}
