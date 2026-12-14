import { useGSAP } from "@gsap/react"
import { gsap } from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"

let registered = false

export function ensureGsapRegistered(): void {
  if (registered || typeof window === "undefined") {
    return
  }
  gsap.registerPlugin(ScrollTrigger, useGSAP)
  registered = true
}

export { gsap, ScrollTrigger, useGSAP }
