import { cn } from "cn"

import type { ReleaseAssetInfo } from "@/server/releases"

export function PlatformIcon({
  platform,
  className = "size-4",
}: {
  platform: ReleaseAssetInfo["platform"]
  className?: string
}) {
  if (platform.startsWith("macos")) {
    return (
      <img
        src="/icons/apple.svg"
        alt=""
        width={24}
        height={24}
        className={cn(className, "shrink-0 brightness-0 invert")}
      />
    )
  }
  if (platform.startsWith("windows") || platform === "portable") {
    return <img src="/icons/windows.svg" alt="" width={24} height={24} className={cn(className, "shrink-0")} />
  }
  return <img src="/icons/linux-tux.svg" alt="" width={24} height={24} className={cn(className, "shrink-0")} />
}
