import { createStore } from "zustand/vanilla"
import { useStore } from "zustand"

import type { ReleaseAssetInfo } from "../../server/releases"

export type DownloadModeFilter = "all" | "portable"

export interface DownloadState {
  modeFilter: DownloadModeFilter
  detectedPlatform: ReleaseAssetInfo["platform"]
}

export const INITIAL_DOWNLOAD_STATE: DownloadState = {
  modeFilter: "all",
  detectedPlatform: "macos-arm64",
}

export const downloadStore = createStore<DownloadState>()(() => ({ ...INITIAL_DOWNLOAD_STATE }))

export function useDownloadStore<T>(selector: (state: DownloadState) => T): T {
  return useStore(downloadStore, selector)
}
