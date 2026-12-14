import type { DownloadState } from "./store"

export const downloadSelectors = {
  modeFilter: (s: DownloadState) => s.modeFilter,
  detectedPlatform: (s: DownloadState) => s.detectedPlatform,
}
