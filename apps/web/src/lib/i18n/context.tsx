import { createContext, useCallback, useContext, useMemo, useSyncExternalStore } from "react"
import type { ReactNode } from "react"

import { enMessages } from "./en"
import { zhMessages } from "./zh"

export type Locale = "en" | "zh-CN"
export type Messages = typeof enMessages | typeof zhMessages

interface I18nContextValue {
  locale: Locale
  setLocale: (next: Locale) => void
  toggleLocale: () => void
  t: Messages
}

const STORAGE_KEY = "adm_web_locale"
const localeListeners = new Set<() => void>()

function subscribeLocale(listener: () => void): () => void {
  localeListeners.add(listener)
  if (typeof window !== "undefined") {
    function onStorage(event: StorageEvent) {
      if (event.key === STORAGE_KEY) {
        listener()
      }
    }
    window.addEventListener("storage", onStorage)
    return () => {
      localeListeners.delete(listener)
      window.removeEventListener("storage", onStorage)
    }
  }
  return () => {
    localeListeners.delete(listener)
  }
}

function getClientLocaleSnapshot(): Locale {
  if (typeof window === "undefined") {
    return "zh-CN"
  }
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY)
    if (saved === "en" || saved === "zh-CN") {
      return saved
    }
  } catch {
    // Ignore storage restrictions
  }
  return "zh-CN"
}

function getServerLocaleSnapshot(): Locale {
  return "zh-CN"
}

const I18nContext = createContext<I18nContextValue>({
  locale: "zh-CN",
  setLocale: () => {},
  toggleLocale: () => {},
  t: zhMessages,
})

export function I18nProvider({ children }: { children: ReactNode }) {
  const locale = useSyncExternalStore(subscribeLocale, getClientLocaleSnapshot, getServerLocaleSnapshot)

  const setLocale = useCallback((next: Locale) => {
    try {
      window.localStorage.setItem(STORAGE_KEY, next)
      document.documentElement.lang = next
    } catch {
      // Ignore storage restrictions
    }
    for (const listener of localeListeners) {
      listener()
    }
  }, [])

  const toggleLocale = useCallback(() => {
    setLocale(locale === "en" ? "zh-CN" : "en")
  }, [locale, setLocale])

  const value = useMemo<I18nContextValue>(
    () => ({
      locale,
      setLocale,
      toggleLocale,
      t: locale === "zh-CN" ? zhMessages : enMessages,
    }),
    [locale, setLocale, toggleLocale],
  )

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>
}

export function useI18n(): I18nContextValue {
  return useContext(I18nContext)
}
