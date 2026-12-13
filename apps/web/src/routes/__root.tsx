import { QueryClientProvider } from "@tanstack/react-query"
import type { QueryClient } from "@tanstack/react-query"
import { createRootRouteWithContext, HeadContent, Link, Outlet, Scripts } from "@tanstack/react-router"
import type { ReactNode } from "react"

import { Footer } from "../components/layout/Footer"
import { Navbar } from "../components/layout/Navbar"
import { Button } from "../components/ui/button"
import { I18nProvider } from "../lib/i18n/context"
import { getAuthContextFn } from "../lib/server/fns"

import appCss from "../styles/app.css?url"

export interface RouterContext {
  queryClient: QueryClient
}

export const Route = createRootRouteWithContext<RouterContext>()({
  loader: async () => {
    const auth = await getAuthContextFn()
    return { auth }
  },
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" },
      { title: "ADM — A pure-Rust desktop app for every download" },
      {
        name: "description",
        content:
          "Dynamic multi-segment work-stealing downloader in pure Rust with lossless HLS/DASH remuxing, 5-browser MV3 capture, and an audited Plugin Hub.",
      },
      { property: "og:type", content: "website" },
      { property: "og:title", content: "ADM — Pure-Rust Download Manager & Plugin Hub" },
      {
        property: "og:description",
        content:
          "Dynamic work-stealing downloads, pure-Rust HLS/DASH remuxing, five-browser MV3 capture, and Draft 2020-12 sandboxed plugins.",
      },
      { name: "twitter:card", content: "summary_large_image" },
      { name: "theme-color", content: "#000000" },
    ],
    links: [
      { rel: "preconnect", href: "https://fonts.googleapis.com" },
      { rel: "preconnect", href: "https://fonts.gstatic.com", crossOrigin: "anonymous" },
      {
        rel: "stylesheet",
        href: "https://fonts.googleapis.com/css2?family=DM+Mono:wght@400;500&display=swap",
      },
      { rel: "stylesheet", href: appCss },
      { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
    ],
  }),
  component: RootLayout,
  notFoundComponent: NotFoundView,
})

function RootLayout() {
  const { auth } = Route.useLoaderData()
  const { queryClient } = Route.useRouteContext()

  return (
    <RootDocument>
      <QueryClientProvider client={queryClient}>
        <I18nProvider>
          <div className="flex min-h-screen flex-col bg-background text-foreground">
            <Navbar user={auth.user} />
            <main id="top" className="flex-1">
              <Outlet />
            </main>
            <Footer />
          </div>
        </I18nProvider>
      </QueryClientProvider>
    </RootDocument>
  )
}

function RootDocument({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <head>
        <HeadContent />
      </head>
      <body>
        {children}
        <Scripts />
      </body>
    </html>
  )
}

function NotFoundView() {
  return (
    <section className="mx-auto flex max-w-xl flex-col items-center gap-4 px-4 py-28 text-center">
      <span className="font-mono text-xs text-muted-foreground">404</span>
      <h1 className="text-3xl font-medium tracking-tight">页面未找到 / Page Not Found</h1>
      <p className="text-sm text-muted-foreground">
        请求的路由或插件 ID 不存在，请返回首页或进入 ADM Plugin Hub 浏览全部插件。
      </p>
      <div className="flex flex-wrap justify-center gap-3 pt-2">
        <Button render={<Link to="/" />} nativeButton={false}>
          返回首页
        </Button>
        <Button variant="outline" render={<Link to="/plugins" />} nativeButton={false}>
          插件中心
        </Button>
      </div>
    </section>
  )
}
