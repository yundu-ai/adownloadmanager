import { useStore } from "zustand"
import { createStore } from "zustand/vanilla"

export interface WorkbenchState {
  selectedTaskId: string
  bisected: boolean
}

export const INITIAL_WORKBENCH_STATE: WorkbenchState = {
  selectedTaskId: "iso",
  bisected: true,
}

export const workbenchStore = createStore<WorkbenchState>()(() => ({ ...INITIAL_WORKBENCH_STATE }))

export function useWorkbenchStore<T>(selector: (state: WorkbenchState) => T): T {
  return useStore(workbenchStore, selector)
}
