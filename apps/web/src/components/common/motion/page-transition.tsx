import { ViewTransition } from "react"
import type { ReactNode } from "react"

export type PageTransitionMode = "directional" | "lateral"

interface PageTransitionProps {
  mode?: PageTransitionMode
  children: ReactNode
}

/**
 * Page-level React 19.3 ViewTransition wrapper.
 * Placed directly before the page's root DOM element so enter/exit triggers fire reliably.
 */
export function PageTransition({ mode = "directional", children }: PageTransitionProps) {
  if (mode === "lateral") {
    return (
      <ViewTransition enter="fade-in" exit="fade-out" default="none">
        {children}
      </ViewTransition>
    )
  }

  return (
    <ViewTransition
      enter={{
        "nav-forward": "nav-forward",
        "nav-back": "nav-back",
        default: "none",
      }}
      exit={{
        "nav-forward": "nav-forward",
        "nav-back": "nav-back",
        default: "none",
      }}
      default="none"
    >
      {children}
    </ViewTransition>
  )
}
