import { QueryClient } from "@tanstack/react-query"
import { createRouter } from "@tanstack/react-router"

import { RoutePendingFallback } from "@/components/common/feedback/route-pending-fallback"
import { createAppI18n, dehydrateI18n, hydrateI18n } from "@/lib/i18n"
import type { DehydratedI18nState } from "@/lib/i18n"
import { localeActions } from "@/stores/locale"

import { routeTree } from "./routeTree.gen"

interface DehydratedRouterPayload {
  i18n: DehydratedI18nState
}

export function getRouter() {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
      },
    },
  })

  const i18n = createAppI18n()

  const router = createRouter({
    routeTree,
    context: { queryClient, i18n },
    dehydrate: (): DehydratedRouterPayload => ({
      i18n: dehydrateI18n(i18n),
    }),
    hydrate: async (dehydrated: DehydratedRouterPayload) => {
      await hydrateI18n(i18n, dehydrated.i18n)
      if (dehydrated?.i18n?.locale) {
        localeActions.syncFromHydration(dehydrated.i18n.locale, i18n)
      }
    },
    defaultPreload: "intent",
    defaultPendingMs: 120,
    defaultPendingMinMs: 250,
    defaultPendingComponent: RoutePendingFallback,
    scrollRestoration: true,
  })

  return router
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof getRouter>
  }
}
