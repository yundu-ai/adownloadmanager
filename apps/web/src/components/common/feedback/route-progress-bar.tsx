import { useRouterState } from "@tanstack/react-router"
import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { Spinner } from "@/components/ui/spinner"

interface ProgressSnapshot {
  active: boolean
  progress: number
  showPill: boolean
}

const IDLE_SNAPSHOT: ProgressSnapshot = { active: false, progress: 0, showPill: false }

/**
 * Top-edge navigation progress bar that responds immediately when a route
 * transition starts (for example, while /download awaits GitHub Releases on SSR).
 */
export function RouteProgressBar() {
  const { t } = useTranslation("common")
  const isNavigating = useRouterState({
    select: (state) => state.status === "pending" || state.isLoading,
  })
  const [snapshot, setSnapshot] = useState<ProgressSnapshot>(IDLE_SNAPSHOT)
  const wasNavigatingRef = useRef(false)

  useEffect(() => {
    if (isNavigating) {
      wasNavigatingRef.current = true
      const startFrame = window.requestAnimationFrame(() => {
        setSnapshot({ active: true, progress: 22, showPill: false })
      })

      const trickleId = window.setInterval(() => {
        setSnapshot((prev) => {
          const base = prev.active ? prev.progress : 22
          if (base >= 88) {
            return prev
          }
          const step = Math.max(2, (90 - base) * 0.18)
          return { ...prev, active: true, progress: Math.min(88, base + step) }
        })
      }, 180)

      const pillTimerId = window.setTimeout(() => {
        setSnapshot((prev) => ({ ...prev, active: true, showPill: true }))
      }, 280)

      return () => {
        window.cancelAnimationFrame(startFrame)
        window.clearInterval(trickleId)
        window.clearTimeout(pillTimerId)
      }
    }

    if (!wasNavigatingRef.current) {
      return
    }
    wasNavigatingRef.current = false

    const finishFrame = window.requestAnimationFrame(() => {
      setSnapshot({ active: true, progress: 100, showPill: false })
    })
    const hideTimerId = window.setTimeout(() => {
      setSnapshot(IDLE_SNAPSHOT)
    }, 240)

    return () => {
      window.cancelAnimationFrame(finishFrame)
      window.clearTimeout(hideTimerId)
    }
  }, [isNavigating])

  const visible = isNavigating || snapshot.active
  if (!visible) {
    return null
  }

  const displayProgress = isNavigating ? Math.max(18, snapshot.progress) : snapshot.progress

  return (
    <div
      className="pointer-events-none fixed inset-x-0 inset-bs-0 z-[70] [view-transition-name:route-progress]"
      role="progressbar"
      aria-label={t("loading.navigating")}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(displayProgress)}
    >
      <div className="h-[2.5px] w-full overflow-clip bg-primary/15">
        <div
          className="h-full origin-left bg-primary shadow-[0_0_12px_var(--primary)] motion-safe:transition-[transform,opacity] motion-safe:duration-200 motion-safe:ease-[var(--ease-out)]"
          style={{
            transform: `scaleX(${displayProgress / 100})`,
            opacity: displayProgress >= 100 ? 0 : 1,
          }}
        />
      </div>

      {isNavigating && snapshot.showPill ? (
        <div className="mx-auto mbs-3 flex w-fit items-center gap-2 rounded-full border border-primary/30 bg-card/95 px-3.5 py-1.5 font-mono text-xs text-foreground shadow-lg backdrop-blur-sm">
          <Spinner className="size-3.5 text-primary" />
          <span>{t("loading.navigating")}</span>
        </div>
      ) : null}
    </div>
  )
}
