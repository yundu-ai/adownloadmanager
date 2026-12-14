import { createFileRoute } from "@tanstack/react-router"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { getLatestReleaseFn } from "@/server/fns"
import { DownloadPage } from "@/pages/download/page"
import { DownloadPendingView } from "@/pages/download/pending-view"

export const Route = createFileRoute("/download")({
  loader: async ({ context }) => {
    const [release] = await Promise.all([
      getLatestReleaseFn(),
      ensureI18nNamespaces(context.i18n, context.locale, ["download"]),
    ])
    return { release }
  },
  head: () => ({
    meta: [{ title: "Download ADM — Cross-Platform Installers & Portable Mode" }],
  }),
  pendingComponent: DownloadPendingView,
  component: DownloadRoute,
})

function DownloadRoute() {
  const { release } = Route.useLoaderData()
  return <DownloadPage release={release} />
}
