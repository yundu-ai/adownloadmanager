import type { WorkbenchState } from "./store"

export const workbenchSelectors = {
  selectedTaskId: (s: WorkbenchState) => s.selectedTaskId,
  bisected: (s: WorkbenchState) => s.bisected,
}
