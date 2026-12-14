import type { LocaleState } from "./store"

export const localeSelectors = {
  locale: (s: LocaleState) => s.locale,
  switching: (s: LocaleState) => s.switching,
  isChinese: (s: LocaleState) => s.locale === "zh-CN",
}
