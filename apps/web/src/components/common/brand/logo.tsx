import { useGSAP } from "@gsap/react"
import { cn } from "cn"
import { gsap } from "gsap"
import { useEffect, useRef } from "react"

export interface BrandLogoProps {
  variant?: "symbol" | "lockup"
  className?: string
  animateOnMount?: boolean
  interactive?: boolean
  label?: string
}

const DIAMOND_PATH = "M128 24 L168 64 L128 104 L88 64 Z"
const LEFT_LANE_PATH = "M36 36 L118 118 V158 L36 76 Z"
const RIGHT_LANE_PATH = "M220 36 V76 L138 158 V118 Z"
const MERGE_CHEVRON_PATH = "M36 100 L128 192 L220 100 V140 L128 232 L36 140 Z"

const WORDMARK_A = "M332 64 H360 L408 192 H382 L371.5 164 H320.5 L310 192 H284 Z M346 96 L328 144 H364 Z"
const WORDMARK_D = "M428 64 H480 A64 64 0 0 1 480 192 H428 Z M452 86 H480 A40 42 0 0 1 480 170 H452 Z"
const WORDMARK_M = "M572 64 H599 L641 148 L683 64 H710 V192 H686 V108 L644 192 H638 L596 108 V192 H572 Z"

export function BrandLogo({
  variant = "lockup",
  className,
  animateOnMount = false,
  interactive = false,
  label = "ADM",
}: BrandLogoProps) {
  const svgRef = useRef<SVGSVGElement | null>(null)
  const hoverCtxRef = useRef<gsap.Context | null>(null)
  const pulseRef = useRef<gsap.core.Timeline | null>(null)

  useGSAP(
    () => {
      if (!animateOnMount || !svgRef.current) {
        return
      }
      const mm = gsap.matchMedia()
      mm.add("(prefers-reduced-motion: no-preference)", () => {
        const tl = gsap.timeline({ defaults: { ease: "power3.out" } })
        tl.from("[data-adm-piece='diamond']", {
          y: -14,
          scale: 0.82,
          opacity: 0,
          transformOrigin: "50% 50%",
          duration: 0.28,
        })
          .from("[data-adm-piece='left']", { x: -12, y: -12, opacity: 0, duration: 0.28 }, "-=0.16")
          .from("[data-adm-piece='right']", { x: 12, y: -12, opacity: 0, duration: 0.28 }, "-=0.24")
          .from(
            "[data-adm-piece='merge']",
            { y: -10, scale: 0.95, opacity: 0, transformOrigin: "50% 50%", duration: 0.28 },
            "-=0.18",
          )

        if (variant === "lockup") {
          tl.from("[data-adm-letter]", { y: 8, opacity: 0, duration: 0.22, stagger: 0.04 }, "-=0.18")
        }

        tl.to("[data-adm-symbol]", {
          scale: 1.03,
          transformOrigin: "50% 50%",
          duration: 0.08,
          ease: "power2.out",
        }).to("[data-adm-symbol]", {
          scale: 1,
          transformOrigin: "50% 50%",
          duration: 0.1,
          ease: "power2.inOut",
        })
      })
    },
    { scope: svgRef, dependencies: [animateOnMount, variant] },
  )

  useEffect(
    () => () => {
      hoverCtxRef.current?.revert()
    },
    [],
  )

  function handlePointerEnter() {
    if (!interactive || !svgRef.current) {
      return
    }
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return
    }
    if (pulseRef.current?.isActive()) {
      return
    }
    hoverCtxRef.current?.revert()
    hoverCtxRef.current = gsap.context(() => {
      const tl = gsap.timeline({ defaults: { ease: "power2.out" } })
      tl.to("[data-adm-piece='diamond']", { y: 8, duration: 0.16 })
        .to("[data-adm-piece='left']", { x: 4, y: 4, duration: 0.16 }, "<")
        .to("[data-adm-piece='right']", { x: -4, y: 4, duration: 0.16 }, "<")
        .to("[data-adm-piece='merge']", { y: 5, duration: 0.16 }, "<0.04")
        .to("[data-adm-piece]", { x: 0, y: 0, duration: 0.24, ease: "power2.inOut", clearProps: "transform" }, ">")
      pulseRef.current = tl
    }, svgRef)
  }

  const viewBox = variant === "symbol" ? "0 0 256 256" : "0 0 740 256"

  return (
    <svg
      ref={svgRef}
      xmlns="http://www.w3.org/2000/svg"
      viewBox={viewBox}
      role="img"
      aria-label={label}
      onPointerEnter={interactive ? handlePointerEnter : undefined}
      className={cn(
        variant === "symbol" ? "size-5 shrink-0" : "h-5.5 w-auto shrink-0",
        "overflow-visible text-foreground",
        className,
      )}
    >
      <g data-adm-symbol>
        <path data-adm-piece="diamond" d={DIAMOND_PATH} className="fill-brand-rust" />
        <path data-adm-piece="left" d={LEFT_LANE_PATH} fill="currentColor" />
        <path data-adm-piece="right" d={RIGHT_LANE_PATH} fill="currentColor" />
        <path data-adm-piece="merge" d={MERGE_CHEVRON_PATH} fill="currentColor" />
      </g>
      {variant === "lockup" ? (
        <g fill="currentColor">
          <path data-adm-letter="a" fillRule="evenodd" d={WORDMARK_A} />
          <path data-adm-letter="d" fillRule="evenodd" d={WORDMARK_D} />
          <path data-adm-letter="m" d={WORDMARK_M} />
        </g>
      ) : null}
    </svg>
  )
}
