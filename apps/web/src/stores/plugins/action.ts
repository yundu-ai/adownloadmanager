import { INITIAL_PLUGIN_HUB_STATE, pluginHubStore } from "./store"

class PluginHubActionImpl {
  setQueryDraft(queryDraft: string | null): void {
    pluginHubStore.setState({ queryDraft })
  }

  reset(): void {
    pluginHubStore.setState({ ...INITIAL_PLUGIN_HUB_STATE })
  }
}

export const pluginHubActions = new PluginHubActionImpl()
