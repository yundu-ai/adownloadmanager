import type { i18n as I18nInstance } from "i18next"
import { startTransition } from "react"

import { isSupportedLocale, switchAppLocale } from "@/lib/i18n"
import { persistClientLocale, readClientStoredLocale } from "@/lib/i18n/locale-cookie"

import { INITIAL_LOCALE_STATE, localeStore } from "./store"
import type { Locale } from "./store"

class LocaleActionImpl {
  private boundI18n: I18nInstance | null = null

  bindI18n(instance: I18nInstance | null): void {
    this.boundI18n = instance
    if (instance && isSupportedLocale(instance.language) && localeStore.getState().locale !== instance.language) {
      localeStore.setState({ locale: instance.language, switching: false })
    }
  }

  syncFromHydration(locale: Locale, instance: I18nInstance): void {
    this.boundI18n = instance
    localeStore.setState({ locale, switching: false })
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale
    }
  }

  hydrateFromStorage(): void {
    if (typeof window === "undefined") {
      return
    }
    const saved = readClientStoredLocale()
    if (saved && saved !== localeStore.getState().locale) {
      void this.setLocale(saved)
    } else if (saved) {
      persistClientLocale(saved)
    }
  }

  async setLocale(next: Locale): Promise<void> {
    const i18n = this.boundI18n
    if (!i18n) {
      persistClientLocale(next)
      localeStore.setState({ locale: next, switching: false })
      return
    }
    localeStore.setState({ switching: true })
    try {
      await switchAppLocale(i18n, next)
      persistClientLocale(next)
      startTransition(() => {
        localeStore.setState({ locale: next, switching: false })
      })
    } catch {
      localeStore.setState({ switching: false })
    }
  }

  toggleLocale(): Promise<void> {
    const i18nLang = this.boundI18n?.language
    const current: Locale = isSupportedLocale(i18nLang) ? i18nLang : localeStore.getState().locale
    return this.setLocale(current === "en" ? "zh-CN" : "en")
  }

  reset(): void {
    this.boundI18n = null
    localeStore.setState({ ...INITIAL_LOCALE_STATE })
  }
}

export const localeActions = new LocaleActionImpl()
