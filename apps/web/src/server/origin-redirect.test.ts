import { describe, expect, it } from "vitest"

import { SITE_ORIGIN } from "@adm/plugin-contract"

import { redirectLegacyOriginRequest } from "./origin-redirect"

describe("redirectLegacyOriginRequest", () => {
  it("redirects adownloadmanager.yunduapi.dev preserving pathname and query string with 308", () => {
    const req = new Request("https://adownloadmanager.yunduapi.dev/plugins/builtin.douyin?tab=versions", {
      method: "GET",
    })
    const res = redirectLegacyOriginRequest(req)
    expect(res).not.toBeNull()
    expect(res?.status).toBe(308)
    expect(res?.headers.get("Location")).toBe(`${SITE_ORIGIN}/plugins/builtin.douyin?tab=versions`)
  })

  it("prevents protocol-relative open redirects on double-slash paths", () => {
    const req = new Request("https://adownloadmanager.yunduapi.dev//evil.example/phish?x=1")
    const res = redirectLegacyOriginRequest(req)
    expect(res?.status).toBe(308)
    expect(res?.headers.get("Location")).toBe(`${SITE_ORIGIN}/evil.example/phish?x=1`)
  })

  it("passes through canonical and localhost requests untouched", () => {
    expect(redirectLegacyOriginRequest(new Request(`${SITE_ORIGIN}/download`))).toBeNull()
    expect(redirectLegacyOriginRequest(new Request("http://localhost:3000/download"))).toBeNull()
  })
})
