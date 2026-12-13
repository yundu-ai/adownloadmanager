import { useGSAP } from "@gsap/react"
import { gsap } from "gsap"
import { DrawSVGPlugin } from "gsap/DrawSVGPlugin"
import { Flip } from "gsap/Flip"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { SplitText } from "gsap/SplitText"

let registered = false

export function ensureGsapRegistered(): void {
  if (registered || typeof window === "undefined") {
    return
  }
  gsap.registerPlugin(useGSAP, ScrollTrigger, SplitText, DrawSVGPlugin, Flip)
  registered = true
}

export { DrawSVGPlugin, Flip, gsap, ScrollTrigger, SplitText, useGSAP }
