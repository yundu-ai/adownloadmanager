import type { ReleaseAssetInfo } from "../../server/releases"
import { downloadStore, INITIAL_DOWNLOAD_STATE } from "./store"
import type { DownloadModeFilter } from "./store"

class DownloadActionImpl {
  setModeFilter(modeFilter: DownloadModeFilter): void {
    downloadStore.setState({ modeFilter })
  }

  detectPlatform(): void {
    if (typeof navigator === "undefined") {
      return
    }
    const ua = navigator.userAgent.toLowerCase()
    let detectedPlatform: ReleaseAssetInfo["platform"] = "macos-arm64"
    if (ua.includes("win")) {
      detectedPlatform = "windows-x64"
    } else if (ua.includes("linux")) {
      detectedPlatform = "linux-deb"
    }
    downloadStore.setState({ detectedPlatform })
  }

  reset(): void {
    downloadStore.setState({ ...INITIAL_DOWNLOAD_STATE })
  }
}

export const downloadActions = new DownloadActionImpl()
