import { LEGACY_SITE_ORIGINS, SITE_ORIGIN } from "@adm/plugin-contract"

const CANONICAL_URL = new URL(SITE_ORIGIN)
const LEGACY_HOSTS = new Set<string>(LEGACY_SITE_ORIGINS.map((origin) => new URL(origin).host.toLowerCase()))

export function redirectLegacyOriginRequest(request: Request): Response | null {
  const incomingUrl = new URL(request.url)
  if (!LEGACY_HOSTS.has(incomingUrl.host.toLowerCase())) {
    return null
  }

  const targetUrl = new URL(CANONICAL_URL)
  targetUrl.pathname = incomingUrl.pathname.replace(/^\/+/, "/")
  targetUrl.search = incomingUrl.search

  return new Response(null, {
    status: 308,
    headers: {
      Location: targetUrl.toString(),
    },
  })
}
