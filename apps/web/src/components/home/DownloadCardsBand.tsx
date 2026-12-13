import { Link } from "@tanstack/react-router"

import { useI18n } from "../../lib/i18n/context"
import { Button } from "../ui/button"
import { DitherWaveCanvas } from "./DitherWaveCanvas"

export function DownloadCardsBand() {
  const { locale } = useI18n()

  const platforms = [
    {
      name: "macOS",
      row1Label: locale === "zh-CN" ? "架构" : "Chips",
      row1Value: "Apple Silicon, Intel x64",
      row2Label: locale === "zh-CN" ? "格式" : "Format",
      row2Value: "ADM.app .dmg · Portable tar.gz",
      cta: locale === "zh-CN" ? "下载 macOS 版" : "Download for macOS",
    },
    {
      name: "Windows",
      row1Label: locale === "zh-CN" ? "架构" : "Arch",
      row1Value: "x64 (NSIS Silent Setup)",
      row2Label: locale === "zh-CN" ? "便携" : "Portable",
      row2Value: "Zero-config portable.flag ZIP",
      cta: locale === "zh-CN" ? "下载 Windows 版" : "Download for Windows",
    },
    {
      name: "Linux",
      row1Label: locale === "zh-CN" ? "格式" : "Packages",
      row1Value: ".deb · .AppImage · tarball",
      row2Label: locale === "zh-CN" ? "依赖" : "Runtime",
      row2Value: "Pure-Rust daemon + Dioxus GUI",
      cta: locale === "zh-CN" ? "下载 Linux 版" : "Download for Linux",
    },
  ]

  return (
    <section id="download-band" className="relative overflow-hidden border-t border-border">
      {/* Flowing monochrome Bayer dither wave behind download cards */}
      <div className="pointer-events-none absolute inset-0 opacity-80">
        <DitherWaveCanvas variant="download" />
      </div>

      <div className="arch-frame arch-crosshair relative z-10 mx-auto max-w-[1320px] px-6 py-24 sm:px-10 sm:py-28">
        <div className="flex flex-col justify-between gap-4 pb-12 lg:flex-row lg:items-end">
          <h2 className="text-4xl leading-none font-medium tracking-[-0.045em] text-foreground sm:text-6xl">
            {locale === "zh-CN" ? "下载 0.1.0" : "Download 0.1.0"}
          </h2>
          <p className="text-sm text-muted-foreground">
            {locale === "zh-CN"
              ? "MIT 开源免费。每个发行版本均附带 SHA256SUMS.txt。"
              : "Open-source MIT. Free forever. Every release ships SHA256SUMS.txt."}
          </p>
        </div>

        <div className="grid gap-4 lg:grid-cols-3">
          {platforms.map((item) => (
            <div
              key={item.name}
              className="flex flex-col justify-between gap-8 rounded-md border border-border bg-background/92 p-7 backdrop-blur-xs"
            >
              <div className="flex flex-col gap-6">
                <h3 className="text-4xl font-medium tracking-[-0.04em] text-foreground sm:text-5xl">
                  {item.name}
                </h3>

                <div className="flex flex-col divide-y divide-border border-y border-border text-xs">
                  <div className="grid grid-cols-3 gap-2 py-3">
                    <span className="text-muted-foreground">{item.row1Label}</span>
                    <span className="col-span-2 font-mono text-foreground">{item.row1Value}</span>
                  </div>
                  <div className="grid grid-cols-3 gap-2 py-3">
                    <span className="text-muted-foreground">{item.row2Label}</span>
                    <span className="col-span-2 font-mono text-foreground">{item.row2Value}</span>
                  </div>
                </div>
              </div>

              <div>
                <Button
                  size="lg"
                  className="rounded-xs px-6 font-medium"
                  render={<Link to="/download" />}
                  nativeButton={false}
                >
                  {item.cta}
                </Button>
              </div>
            </div>
          ))}
        </div>
      </div>
    </section>
  )
}
