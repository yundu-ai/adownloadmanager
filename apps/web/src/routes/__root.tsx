import type { QueryClient } from "@tanstack/react-query"
import { createRootRouteWithContext } from "@tanstack/react-router"
import type { i18n as I18nInstance } from "i18next"

import { AppLayout } from "@/components/layout/shell/app-shell"
import { NotFoundView } from "@/components/layout/shell/not-found"
import { ensureI18nNamespaces } from "@/lib/i18n"
import { readRequestLocale } from "@/lib/i18n/locale-cookie"
import { getAuthContextFn } from "@/server/fns"

import appCss from "@/styles/app.css?url"

export interface RouterContext {
  queryClient: QueryClient
  i18n: I18nInstance
}

export const Route = createRootRouteWithContext<RouterContext>()({
  beforeLoad: async ({ context }) => {
    const locale = readRequestLocale()
    await ensureI18nNamespaces(context.i18n, locale, ["common"])
    return { locale }
  },
  loader: async ({ context }) => {
    const auth = await getAuthContextFn()
    return { auth, locale: context.locale }
  },
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" },
      { name: "color-scheme", content: "dark" },
      { title: "ADM: Rust download manager for desktop" },
      {
        name: "description",
        content:
          "Dynamic 8-connection work-stealing downloads, pure-Rust HLS and DASH remuxing to MP4, and Draft 2020-12 sandboxed plugins on macOS, Windows and Linux.",
      },
      { property: "og:type", content: "website" },
      { property: "og:title", content: "ADM: Rust download manager for desktop" },
      {
        property: "og:description",
        content:
          "Dynamic 8-connection work-stealing downloads, pure-Rust HLS and DASH remuxing to MP4, and Draft 2020-12 sandboxed plugins.",
      },
      { property: "og:image", content: "/share.jpg" },
      { name: "twitter:card", content: "summary_large_image" },
      { name: "theme-color", content: "#0f1f10" },
    ],
    links: [
      { rel: "preconnect", href: "https://fonts.googleapis.com" },
      { rel: "preconnect", href: "https://fonts.gstatic.com", crossOrigin: "anonymous" },
      {
        rel: "stylesheet",
        href: "https://fonts.googleapis.com/css2?family=Manrope:wght@400..700&family=JetBrains+Mono:wght@400..500&display=swap",
      },
      { rel: "stylesheet", href: appCss },
      { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
      { rel: "icon", href: "/favicon.ico", sizes: "48x48" },
      { rel: "apple-touch-icon", href: "/apple-touch-icon.png" },
      { rel: "manifest", href: "/site.webmanifest" },
    ],
  }),
  component: RootRouteComponent,
  notFoundComponent: NotFoundView,
})

function RootRouteComponent() {
  const { auth, locale } = Route.useLoaderData()
  const { queryClient, i18n } = Route.useRouteContext()
  return <AppLayout queryClient={queryClient} i18n={i18n} locale={locale} user={auth.user} />
}
