import type { i18n as I18nInstance } from "i18next"
import { useEffect } from "react"
import type { ReactNode } from "react"
import { I18nextProvider, useTranslation } from "react-i18next"

import { DEFAULT_LOCALE, isSupportedLocale } from "@/lib/i18n/resources"
import type { Locale } from "@/lib/i18n/resources"
import { localeActions, localeSelectors, useLocaleStore } from "@/stores/locale"

export type { Locale }

export function I18nProvider({ i18n, children }: { i18n: I18nInstance; children: ReactNode }) {
  useEffect(() => {
    localeActions.bindI18n(i18n)
    localeActions.hydrateFromStorage()
  }, [i18n])

  return <I18nextProvider i18n={i18n}>{children}</I18nextProvider>
}

export function useLocale() {
  const { i18n } = useTranslation()
  const switching = useLocaleStore(localeSelectors.switching)
  const locale: Locale = isSupportedLocale(i18n.language) ? i18n.language : DEFAULT_LOCALE

  return {
    locale,
    switching,
    setLocale: (next: Locale) => localeActions.setLocale(next),
    toggleLocale: () => localeActions.toggleLocale(),
  }
}
