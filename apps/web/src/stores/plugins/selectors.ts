import type { PluginHubState } from "./store"

export const pluginHubSelectors = {
  queryDraft: (s: PluginHubState) => s.queryDraft,
}
