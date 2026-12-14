import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"

export interface PluginHubState {
  queryDraft: string | null
}

export const INITIAL_PLUGIN_HUB_STATE: PluginHubState = {
  queryDraft: null,
}

export const pluginHubStore = createStore<PluginHubState>()(() => ({ ...INITIAL_PLUGIN_HUB_STATE }))

export function usePluginHubStore<T>(selector: (state: PluginHubState) => T): T {
  return useStore(pluginHubStore, selector)
}
