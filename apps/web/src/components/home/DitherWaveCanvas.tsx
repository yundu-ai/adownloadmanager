import { cn } from "cn"
import { useEffect, useRef } from "react"

interface DitherWaveCanvasProps {
  variant?: "hero" | "band" | "download"
  className?: string
}

// 4x4 Bayer ordered dithering threshold matrix (0..15 normalized to 0..1)
const BAYER_4X4 = [
  [0 / 16, 8 / 16, 2 / 16, 10 / 16],
  [12 / 16, 4 / 16, 14 / 16, 6 / 16],
  [3 / 16, 11 / 16, 1 / 16, 9 / 16],
  [15 / 16, 7 / 16, 13 / 16, 5 / 16],
] as const

export function DitherWaveCanvas({ variant = "hero", className }: DitherWaveCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) {
      return
    }
    const ctx = canvas.getContext("2d")
    if (!ctx) {
      return
    }

    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    let rafId = 0
    let visible = true
    let lastFrameTime = 0
    const cell = 5

    function resize() {
      if (!canvas) {
        return
      }
      const rect = canvas.getBoundingClientRect()
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
      canvas.width = Math.max(1, Math.floor(rect.width * dpr))
      canvas.height = Math.max(1, Math.floor(rect.height * dpr))
      ctx?.setTransform(dpr, 0, 0, dpr, 0, 0)
    }

    function drawFrame(t: number) {
      if (!canvas || !ctx) {
        return
      }
      const width = canvas.getBoundingClientRect().width
      const height = canvas.getBoundingClientRect().height
      if (width <= 0 || height <= 0) {
        return
      }

      const isLight = document.documentElement.classList.contains("light")
      const fgRgb = isLight ? "10, 10, 9" : "242, 242, 238"

      ctx.clearRect(0, 0, width, height)

      const cols = Math.ceil(width / cell)
      const rows = Math.ceil(height / cell)

      for (let ry = 0; ry < rows; ry += 1) {
        const ny = ry / rows
        for (let rx = 0; rx < cols; rx += 1) {
          const nx = rx / cols

          // Layered wave field evoking multi-segment parallel bandwidth streams
          const waveA = Math.sin(nx * 5.2 - t * 0.55 + Math.cos(ny * 3.1 + t * 0.25) * 1.4)
          const waveB = Math.cos((nx * 2.8 + ny * 4.2) + t * 0.35)
          const waveC = Math.sin(nx * 10.5 - ny * 2.2 - t * 0.8) * 0.35
          let energy = (waveA * 0.48 + waveB * 0.36 + waveC * 0.26 + 1) * 0.5

          // Shape spatial falloff cleanly by placement variant
          if (variant === "hero") {
            const rightBias = Math.pow(Math.max(0, (nx - 0.14) / 0.86), 1.35)
            const bottomBias = Math.pow(Math.max(0, (ny - 0.08) / 0.92), 1.15)
            const horizonBand = Math.exp(-Math.pow((ny - 0.86) / 0.24, 2)) * 0.52
            energy = energy * (rightBias * bottomBias * 1.15 + horizonBand * rightBias)
          } else if (variant === "band") {
            const rightBias = Math.pow(Math.max(0, (nx - 0.22) / 0.78), 1.1)
            const topCurve = Math.exp(-Math.pow((ny - 0.35) / 0.42, 2))
            energy = energy * rightBias * topCurve * 0.95
          } else {
            const centerWave = Math.exp(-Math.pow((ny - 0.72) / 0.32, 2))
            energy = energy * centerWave * 0.92
          }

          const threshold = BAYER_4X4[ry & 3]?.[rx & 3] ?? 0.5
          if (energy > threshold * 0.92) {
            const alpha = Math.min(0.88, Math.max(0.12, (energy - threshold * 0.55) * 1.35))
            const dotSize = energy > 0.72 ? 2.6 : energy > 0.45 ? 2 : 1.4
            ctx.fillStyle = `rgba(${fgRgb}, ${alpha.toFixed(2)})`
            ctx.fillRect(rx * cell, ry * cell, dotSize, dotSize)
          }
        }
      }
    }

    resize()
    drawFrame(0.6)

    if (reduced) {
      window.addEventListener("resize", resize)
      return () => window.removeEventListener("resize", resize)
    }

    const observer = new IntersectionObserver(
      (entries) => {
        visible = entries.some((entry) => entry.isIntersecting)
      },
      { threshold: 0.02 },
    )
    observer.observe(canvas)

    function loop(now: number) {
      if (visible && now - lastFrameTime >= 45) {
        lastFrameTime = now
        drawFrame(now * 0.001)
      }
      rafId = requestAnimationFrame(loop)
    }
    rafId = requestAnimationFrame(loop)

    window.addEventListener("resize", resize)
    return () => {
      cancelAnimationFrame(rafId)
      observer.disconnect()
      window.removeEventListener("resize", resize)
    }
  }, [variant])

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className={cn("pointer-events-none block h-full w-full", className)}
    />
  )
}
