import { describe, expect, it } from "vitest"

import {
  createAppI18n,
  dehydrateI18n,
  ensureI18nNamespaces,
  hydrateI18n,
  I18N_NAMESPACES,
  switchAppLocale,
} from "./index"
import {
  parseLocaleFromCookieHeader,
  persistClientLocale,
  readClientStoredLocale,
  resetClientLocaleCache,
} from "./locale-cookie"
import { loadNamespaceResource } from "./resources"

function collectKeyShape(value: unknown, prefix = ""): string[] {
  if (Array.isArray(value)) {
    const shapes = [`${prefix}[len=${value.length}]`]
    value.forEach((item, index) => {
      if (item && typeof item === "object") {
        shapes.push(...collectKeyShape(item, `${prefix}[${index}]`))
      }
    })
    return shapes
  }
  if (value && typeof value === "object") {
    return Object.keys(value)
      .toSorted()
      .flatMap((key) => {
        const nextPrefix = prefix ? `${prefix}.${key}` : key
        const child = (value as Record<string, unknown>)[key]
        if (child && typeof child === "object") {
          return collectKeyShape(child, nextPrefix)
        }
        return [nextPrefix]
      })
  }
  return prefix ? [prefix] : []
}

describe("i18next lazy JSON locales", () => {
  it("keeps identical key and array shapes across en and zh-CN namespaces", async () => {
    const pairs = await Promise.all(
      I18N_NAMESPACES.map(async (ns) => {
        const [enResource, zhResource] = await Promise.all([
          loadNamespaceResource("en", ns),
          loadNamespaceResource("zh-CN", ns),
        ])
        return { ns, enResource, zhResource }
      }),
    )
    for (const { ns, enResource, zhResource } of pairs) {
      expect(collectKeyShape(zhResource), `Namespace "${ns}" key parity mismatch`).toEqual(collectKeyShape(enResource))
    }
  })

  it("lazily loads only requested namespaces and isolates per-request instances", async () => {
    const i18n = createAppI18n("en")
    expect(i18n.hasResourceBundle("en", "home")).toBe(false)
    expect(i18n.hasResourceBundle("en", "download")).toBe(false)

    await ensureI18nNamespaces(i18n, "en", ["common", "plugins"])
    expect(i18n.hasResourceBundle("en", "common")).toBe(true)
    expect(i18n.hasResourceBundle("en", "plugins")).toBe(true)
    expect(i18n.hasResourceBundle("en", "download")).toBe(false)
    expect(i18n.hasResourceBundle("zh-CN", "plugins")).toBe(false)

    expect(i18n.t("plugins:totalFound", { count: 1 })).toBe("1 plugin found")
    expect(i18n.t("plugins:totalFound", { count: 5 })).toBe("5 plugins found")
  })

  it("dehydrates SSR bundles and switches languages lazily without missing keys", async () => {
    const serverI18n = createAppI18n("zh-CN")
    await ensureI18nNamespaces(serverI18n, "zh-CN", ["common", "plugins"])

    const dehydrated = dehydrateI18n(serverI18n)
    expect(dehydrated.locale).toBe("zh-CN")
    expect(Object.keys(dehydrated.resources["zh-CN"] ?? {}).toSorted()).toEqual(["common", "plugins"])

    const clientI18n = createAppI18n("en")
    await hydrateI18n(clientI18n, dehydrated)
    expect(clientI18n.language).toBe("zh-CN")
    expect(clientI18n.t("plugins:totalFound", { count: 3 })).toBe("共 3 个插件")
    expect(clientI18n.t("plugins:detail.installSteps", { id: "demo.pkg", returnObjects: true })).toEqual([
      "下载并解压 .zip 插件目录。",
      "将目录放入 <adm_data_dir>/plugins/demo.pkg/（便携模式放入 <exe_dir>/data/plugins/demo.pkg/）。",
      "打开 ADM 桌面端 → 设置 → 插件，点击「重新加载」。",
    ])

    await switchAppLocale(clientI18n, "en")
    expect(clientI18n.language).toBe("en")
    expect(clientI18n.t("common:nav.plugins")).toBe("Plugins")
    expect(clientI18n.t("plugins:totalFound", { count: 3 })).toBe("3 plugins found")
  })

  it("parses supported locales from Cookie headers safely", () => {
    expect(parseLocaleFromCookieHeader("foo=bar; adm_web_locale=zh-CN; other=1")).toBe("zh-CN")
    expect(parseLocaleFromCookieHeader("adm_web_locale=en")).toBe("en")
    expect(parseLocaleFromCookieHeader("adm_web_locale=fr-FR")).toBeNull()
    expect(parseLocaleFromCookieHeader(null)).toBeNull()
  })

  it("caches persisted client locale in memory and invalidates on reset", () => {
    resetClientLocaleCache()
    expect(readClientStoredLocale()).toBeNull()
    persistClientLocale("zh-CN")
    expect(readClientStoredLocale()).toBe("zh-CN")
    persistClientLocale("en")
    expect(readClientStoredLocale()).toBe("en")
    resetClientLocaleCache()
  })
})
