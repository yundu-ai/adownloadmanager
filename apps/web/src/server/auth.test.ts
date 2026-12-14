import { describe, expect, it } from "vitest"

import { SITE_ORIGIN } from "@adm/plugin-contract"

import {
  buildClearSessionCookieHeader,
  buildSessionCookieHeader,
  isLocalhostUrl,
  parseCookieValue,
  SESSION_COOKIE_NAME,
} from "./auth-utils"

describe("@adm/web auth helpers", () => {
  it("parses session cookies cleanly from Cookie headers", () => {
    const header = `foo=bar; ${SESSION_COOKIE_NAME}=abc%2B123; theme=light`
    expect(parseCookieValue(header, SESSION_COOKIE_NAME)).toBe("abc+123")
    expect(parseCookieValue(header, "missing")).toBeNull()
    expect(parseCookieValue(null, SESSION_COOKIE_NAME)).toBeNull()
  })

  it("sets HttpOnly, SameSite=Lax, and conditional Secure flag on session cookies", () => {
    const httpsCookie = buildSessionCookieHeader("tok123", `${SITE_ORIGIN}/api/auth/callback`)
    expect(httpsCookie).toContain("HttpOnly")
    expect(httpsCookie).toContain("SameSite=Lax")
    expect(httpsCookie).toContain("Secure")

    const httpLocalCookie = buildSessionCookieHeader("tok123", "http://localhost:3000/submit")
    expect(httpLocalCookie).toContain("HttpOnly")
    expect(httpLocalCookie).not.toContain("Secure")

    const cleared = buildClearSessionCookieHeader(`${SITE_ORIGIN}/api/auth/logout`)
    expect(cleared).toContain("Max-Age=0")
    expect(cleared).toContain("Secure")
  })

  it("strictly identifies localhost origins for dev auth guard", () => {
    expect(isLocalhostUrl("http://localhost:3000/submit")).toBe(true)
    expect(isLocalhostUrl("http://127.0.0.1:8787/api/auth/dev-login")).toBe(true)
    expect(isLocalhostUrl(`${SITE_ORIGIN}/submit`)).toBe(false)
    expect(isLocalhostUrl("https://localhost.evil.com/submit")).toBe(false)
    expect(isLocalhostUrl("not-a-url")).toBe(false)
  })
})
