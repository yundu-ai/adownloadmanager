import { createIsomorphicFn } from "@tanstack/react-start"
import { getRequest } from "@tanstack/react-start/server"

import { DEFAULT_LOCALE, isSupportedLocale, LOCALE_COOKIE_NAME, LOCALE_STORAGE_KEY } from "./resources"
import type { Locale } from "./resources"

const LOCALE_COOKIE_MAX_AGE = 60 * 60 * 24 * 365

let cachedClientLocale: Locale | null | undefined
let storageListenerAttached = false

function attachStorageInvalidation(): void {
  if (storageListenerAttached || typeof window === "undefined") {
    return
  }
  storageListenerAttached = true
  window.addEventListener("storage", (event) => {
    if (event.key === null || event.key === LOCALE_STORAGE_KEY) {
      cachedClientLocale = undefined
    }
  })
}

export function resetClientLocaleCache(): void {
  cachedClientLocale = undefined
}

export function parseLocaleFromCookieHeader(cookieHeader: string | null | undefined): Locale | null {
  if (!cookieHeader) {
    return null
  }
  for (const part of cookieHeader.split(";")) {
    const eqIndex = part.indexOf("=")
    if (eqIndex <= 0) {
      continue
    }
    const name = part.slice(0, eqIndex).trim()
    if (name !== LOCALE_COOKIE_NAME) {
      continue
    }
    const rawValue = part.slice(eqIndex + 1).trim()
    try {
      const decoded = decodeURIComponent(rawValue)
      if (isSupportedLocale(decoded)) {
        return decoded
      }
    } catch {
      if (isSupportedLocale(rawValue)) {
        return rawValue
      }
    }
  }
  return null
}

/**
 * Reads persisted client locale with a module-level memory cache (`js-cache-storage`)
 * so repeated reads avoid synchronous `document.cookie` / `localStorage` I/O.
 */
export function readClientStoredLocale(): Locale | null {
  if (cachedClientLocale !== undefined) {
    return cachedClientLocale
  }
  attachStorageInvalidation()

  if (typeof document !== "undefined") {
    const fromCookie = parseLocaleFromCookieHeader(document.cookie)
    if (fromCookie) {
      cachedClientLocale = fromCookie
      return fromCookie
    }
  }
  if (typeof window !== "undefined") {
    try {
      const fromStorage = window.localStorage.getItem(LOCALE_STORAGE_KEY)
      if (isSupportedLocale(fromStorage)) {
        cachedClientLocale = fromStorage
        return fromStorage
      }
    } catch {
      // Ignore storage access errors in private browsing modes
    }
  }
  cachedClientLocale = null
  return null
}

export function persistClientLocale(locale: Locale): void {
  cachedClientLocale = locale
  if (typeof document !== "undefined") {
    document.cookie = `${LOCALE_COOKIE_NAME}=${encodeURIComponent(locale)}; path=/; max-age=${LOCALE_COOKIE_MAX_AGE}; samesite=lax`
    document.documentElement.lang = locale
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(LOCALE_STORAGE_KEY, locale)
    } catch {
      // Ignore storage access errors in private browsing modes
    }
  }
}

export const readRequestLocale = createIsomorphicFn()
  .server((): Locale => {
    try {
      const request = getRequest()
      return parseLocaleFromCookieHeader(request.headers.get("cookie")) ?? DEFAULT_LOCALE
    } catch {
      return DEFAULT_LOCALE
    }
  })
  .client((): Locale => readClientStoredLocale() ?? DEFAULT_LOCALE)
