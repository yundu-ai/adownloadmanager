import { beforeEach, describe, expect, it } from "vitest"

import { downloadActions, downloadSelectors, downloadStore } from "./download"
import { localeActions, localeSelectors, localeStore } from "./locale"
import { pluginHubActions, pluginHubSelectors, pluginHubStore } from "./plugins"
import { workbenchActions, workbenchSelectors, workbenchStore } from "./workbench"

describe("ADM web Zustand stores", () => {
  beforeEach(() => {
    localeActions.reset()
    workbenchActions.reset()
    downloadActions.reset()
    pluginHubActions.reset()
  })

  it("manages locale state via localeActions and selectors", async () => {
    expect(localeSelectors.locale(localeStore.getState())).toBe("en")
    await localeActions.toggleLocale()
    expect(localeSelectors.locale(localeStore.getState())).toBe("zh-CN")
    expect(localeSelectors.isChinese(localeStore.getState())).toBe(true)
    await localeActions.setLocale("en")
    expect(localeSelectors.locale(localeStore.getState())).toBe("en")
  })

  it("switches workbench task and toggles 4 KiB work-stealing", () => {
    expect(workbenchSelectors.selectedTaskId(workbenchStore.getState())).toBe("iso")
    expect(workbenchSelectors.bisected(workbenchStore.getState())).toBe(true)
    workbenchActions.selectTask("hls")
    workbenchActions.toggleBisect()
    expect(workbenchSelectors.selectedTaskId(workbenchStore.getState())).toBe("hls")
    expect(workbenchSelectors.bisected(workbenchStore.getState())).toBe(false)
    workbenchActions.setBisected(true)
    expect(workbenchSelectors.bisected(workbenchStore.getState())).toBe(true)
  })

  it("updates download filter and plugin search draft", () => {
    downloadActions.setModeFilter("portable")
    expect(downloadSelectors.modeFilter(downloadStore.getState())).toBe("portable")
    pluginHubActions.setQueryDraft("douyin")
    expect(pluginHubSelectors.queryDraft(pluginHubStore.getState())).toBe("douyin")
  })
})
