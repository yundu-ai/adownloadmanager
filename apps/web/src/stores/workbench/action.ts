import { INITIAL_WORKBENCH_STATE, workbenchStore } from "./store"

class WorkbenchActionImpl {
  selectTask(taskId: string): void {
    workbenchStore.setState({ selectedTaskId: taskId })
  }

  setBisected(bisected: boolean): void {
    workbenchStore.setState({ bisected })
  }

  toggleBisect(): void {
    workbenchStore.setState((prev) => ({ bisected: !prev.bisected }))
  }

  reset(): void {
    workbenchStore.setState({ ...INITIAL_WORKBENCH_STATE })
  }
}

export const workbenchActions = new WorkbenchActionImpl()
