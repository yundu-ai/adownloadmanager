import handler, { createServerEntry } from "@tanstack/react-start/server-entry"

import { redirectLegacyOriginRequest } from "./server/origin-redirect"

export default createServerEntry({
  async fetch(request) {
    const redirected = redirectLegacyOriginRequest(request)
    if (redirected) {
      return redirected
    }
    return handler.fetch(request)
  },
})
