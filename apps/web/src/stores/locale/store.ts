import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"

import { DEFAULT_LOCALE } from "@/lib/i18n/resources"
import type { Locale } from "@/lib/i18n/resources"

export type { Locale }

export interface LocaleState {
  locale: Locale
  switching: boolean
}

export const INITIAL_LOCALE_STATE: LocaleState = {
  locale: DEFAULT_LOCALE,
  switching: false,
}

export const localeStore = createStore<LocaleState>()(() => ({ ...INITIAL_LOCALE_STATE }))

export function useLocaleStore<T>(selector: (state: LocaleState) => T): T {
  return useStore(localeStore, selector)
}
