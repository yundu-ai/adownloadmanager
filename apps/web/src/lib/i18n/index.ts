import { createInstance } from "i18next"
import type { BackendModule, i18n as I18nInstance } from "i18next"
import { initReactI18next } from "react-i18next"

import {
  DEFAULT_LOCALE,
  I18N_NAMESPACES,
  isSupportedLocale,
  loadNamespaceResource,
  SUPPORTED_LOCALES,
} from "./resources"
import type { I18nNamespace, Locale, NamespaceResource } from "./resources"

export type { I18nNamespace, Locale, NamespaceResource }
export { DEFAULT_LOCALE, I18N_NAMESPACES, isSupportedLocale, SUPPORTED_LOCALES }

export interface DehydratedI18nState {
  locale: Locale
  resources: Record<string, Record<string, NamespaceResource>>
}

const lazyJsonBackend: BackendModule = {
  type: "backend",
  init() {},
  read(language, namespace, callback) {
    const locale: Locale = isSupportedLocale(language) ? language : DEFAULT_LOCALE
    const ns = namespace as I18nNamespace
    if (!I18N_NAMESPACES.includes(ns)) {
      callback(null, {})
      return
    }
    loadNamespaceResource(locale, ns)
      .then((resource) => callback(null, resource))
      .catch((error) => callback(error as Error, null))
  },
}

/**
 * Creates an isolated i18next instance (one per SSR request via getRouter(),
 * one singleton on the client) configured with lazy JSON namespace loading.
 */
export function createAppI18n(initialLocale: Locale = DEFAULT_LOCALE): I18nInstance {
  const instance = createInstance()
  instance.use(lazyJsonBackend).use(initReactI18next)
  void instance.init({
    lng: initialLocale,
    fallbackLng: DEFAULT_LOCALE,
    supportedLngs: [...SUPPORTED_LOCALES],
    defaultNS: "common",
    ns: [],
    partialBundledLanguages: true,
    initAsync: false,
    interpolation: {
      escapeValue: false,
    },
    react: {
      useSuspense: false,
    },
  })
  return instance
}

export async function ensureI18nNamespaces(
  instance: I18nInstance,
  locale: Locale,
  namespaces: readonly I18nNamespace[],
): Promise<void> {
  const missing = namespaces.filter((ns) => !instance.hasResourceBundle(locale, ns))
  if (missing.length > 0) {
    const loaded = await Promise.all(
      missing.map(async (ns) => [ns, await loadNamespaceResource(locale, ns)] as const),
    )
    for (const [ns, data] of loaded) {
      instance.addResourceBundle(locale, ns, data, true, true)
    }
  }
  if (instance.language !== locale) {
    await instance.changeLanguage(locale)
  }
}

export function getLoadedNamespaces(instance: I18nInstance): I18nNamespace[] {
  const loaded = new Set<I18nNamespace>(["common"])
  for (const locale of SUPPORTED_LOCALES) {
    const langStore = instance.services?.resourceStore?.data?.[locale]
    if (!langStore) {
      continue
    }
    for (const ns of Object.keys(langStore)) {
      if (I18N_NAMESPACES.includes(ns as I18nNamespace)) {
        loaded.add(ns as I18nNamespace)
      }
    }
  }
  return [...loaded]
}

export function dehydrateI18n(instance: I18nInstance): DehydratedI18nState {
  const locale: Locale = isSupportedLocale(instance.language) ? instance.language : DEFAULT_LOCALE
  const bundleMap: Record<string, NamespaceResource> = {}
  const langStore = instance.services?.resourceStore?.data?.[locale]
  if (langStore) {
    for (const [ns, data] of Object.entries(langStore)) {
      if (data && typeof data === "object") {
        bundleMap[ns] = data as NamespaceResource
      }
    }
  }
  return {
    locale,
    resources: {
      [locale]: bundleMap,
    },
  }
}

export async function hydrateI18n(instance: I18nInstance, state: DehydratedI18nState | undefined): Promise<void> {
  if (!state) {
    return
  }
  const locale: Locale = isSupportedLocale(state.locale) ? state.locale : DEFAULT_LOCALE
  const langBundles = state.resources[locale]
  if (langBundles) {
    for (const [ns, data] of Object.entries(langBundles)) {
      instance.addResourceBundle(locale, ns, data, true, true)
    }
  }
  if (instance.language !== locale) {
    await instance.changeLanguage(locale)
  }
}

export async function switchAppLocale(instance: I18nInstance, nextLocale: Locale): Promise<void> {
  const activeNamespaces = getLoadedNamespaces(instance)
  await ensureI18nNamespaces(instance, nextLocale, activeNamespaces)
}
