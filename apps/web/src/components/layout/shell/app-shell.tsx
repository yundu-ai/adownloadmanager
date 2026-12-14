import { QueryClientProvider } from "@tanstack/react-query"
import type { QueryClient } from "@tanstack/react-query"
import { Outlet, useRouterState } from "@tanstack/react-router"
import type { i18n as I18nInstance } from "i18next"

import { RouteProgressBar } from "@/components/common/feedback/route-progress-bar"
import { I18nProvider } from "@/lib/i18n/context"
import type { Locale } from "@/lib/i18n/resources"
import type { PublicUser } from "@/server/auth"

import { Footer } from "./footer"
import { Navbar } from "./navbar"
import { RootDocument } from "./root-document"

interface AppLayoutProps {
  queryClient: QueryClient
  i18n: I18nInstance
  locale: Locale
  user: PublicUser | null
}

export function AppLayout({ queryClient, i18n, locale, user }: AppLayoutProps) {
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const isHome = pathname === "/"

  return (
    <RootDocument locale={locale}>
      <QueryClientProvider client={queryClient}>
        <I18nProvider i18n={i18n}>
          <RouteProgressBar />
          <Navbar user={user} isHome={isHome} />
          <main id="top" className="content-grid flex-1">
            <Outlet />
          </main>
          <Footer isHome={isHome} />
        </I18nProvider>
      </QueryClientProvider>
    </RootDocument>
  )
}
