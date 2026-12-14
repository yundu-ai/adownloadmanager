/*
 * type: software (site-kind: software, page-type: software)
 * deal: hero centred, palette forest-pale-lime (#0f1f10 / #162a17 / #ffffff / #c6f19d), type manrope (Manrope + JetBrains Mono),
 *       radius sharp, ground sky, nav nav-mega, footer footer-columns, close close-type, rhythm dark-band (ground-inverse),
 *       buttons arrow, mark wordmark (/favicon.svg), effect gradient-mesh (hero), card painterly-landscape (still),
 *       grounds workbench=plain architecture=bg-mist plugins=ground-inverse platforms=plain questions=bg-band,
 *       moments liquid-type (#statement) and line-carries-colour (#plugins).
 */
import { createFileRoute } from "@tanstack/react-router"

import { ensureI18nNamespaces } from "@/lib/i18n"
import { HomePage } from "@/pages/home/page"
import { listPluginsFn } from "@/server/fns"

export const Route = createFileRoute("/")({
  loader: async ({ context }) => {
    const [featuredPlugins] = await Promise.all([
      listPluginsFn({ data: { sort: "downloads", limit: 4 } }),
      ensureI18nNamespaces(context.i18n, context.locale, ["home"]),
    ])
    return { featuredPlugins }
  },
  component: HomeRoute,
})

function HomeRoute() {
  const { featuredPlugins } = Route.useLoaderData()
  return <HomePage featuredPlugins={featuredPlugins} />
}
