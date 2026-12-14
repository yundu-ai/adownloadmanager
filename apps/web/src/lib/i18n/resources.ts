export const SUPPORTED_LOCALES = ["en", "zh-CN"] as const
export type Locale = (typeof SUPPORTED_LOCALES)[number]

export const DEFAULT_LOCALE: Locale = "en"
export const LOCALE_STORAGE_KEY = "adm_web_locale"
export const LOCALE_COOKIE_NAME = "adm_web_locale"

export const I18N_NAMESPACES = ["common", "home", "download", "plugins", "submit", "docs"] as const
export type I18nNamespace = (typeof I18N_NAMESPACES)[number]

export type JsonPrimitive = string | number | boolean | null
export type JsonValue = JsonPrimitive | JsonValue[] | { [key: string]: JsonValue }
export type NamespaceResource = { [key: string]: JsonValue }

export function isSupportedLocale(value: unknown): value is Locale {
  return value === "en" || value === "zh-CN"
}

/**
 * Statically analyzable per-module dynamic imports so Vite splits each
 * `locales/<lang>/<module>.json` into its own lazy chunk.
 */
const NAMESPACE_LOADERS: Record<Locale, Record<I18nNamespace, () => Promise<{ default: NamespaceResource }>>> = {
  en: {
    common: () => import("@/locales/en/common.json"),
    home: () => import("@/locales/en/home.json"),
    download: () => import("@/locales/en/download.json"),
    plugins: () => import("@/locales/en/plugins.json"),
    submit: () => import("@/locales/en/submit.json"),
    docs: () => import("@/locales/en/docs.json"),
  },
  "zh-CN": {
    common: () => import("@/locales/zh-CN/common.json"),
    home: () => import("@/locales/zh-CN/home.json"),
    download: () => import("@/locales/zh-CN/download.json"),
    plugins: () => import("@/locales/zh-CN/plugins.json"),
    submit: () => import("@/locales/zh-CN/submit.json"),
    docs: () => import("@/locales/zh-CN/docs.json"),
  },
}

export async function loadNamespaceResource(locale: Locale, ns: I18nNamespace): Promise<NamespaceResource> {
  const mod = await NAMESPACE_LOADERS[locale][ns]()
  return mod.default
}
