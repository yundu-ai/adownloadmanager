import { cn } from "cn"
import type { HTMLAttributes } from "react"

export type ShineBorderProps = HTMLAttributes<HTMLDivElement>

/**
 * Pure Tailwind CSS v4 animated border highlight adapted from ironside.rs's ShineBorder.
 * Uses longhand mask properties so Tailwind utility order never resets mask-composite.
 */
export function ShineBorder({ className, ...props }: ShineBorderProps) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "pointer-events-none absolute inset-0 size-full rounded-[inherit] p-px",
        "bg-[radial-gradient(transparent,transparent,var(--primary),var(--status-ok),transparent,transparent)] bg-[length:300%_300%]",
        "[mask-image:linear-gradient(oklch(1_0_none)_0_0),linear-gradient(oklch(1_0_none)_0_0)]",
        "[mask-clip:content-box,border-box]",
        "[-webkit-mask-clip:content-box,border-box]",
        "[mask-composite:exclude] [-webkit-mask-composite:xor]",
        "motion-safe:animate-shine motion-safe:will-change-[background-position]",
        className,
      )}
      {...props}
    />
  )
}
