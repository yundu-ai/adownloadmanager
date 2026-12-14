# ADM Brand Identity & Cross-Platform Icon Guidelines

**Mark Name:** Payload Conduit  
**Category:** Abstract Geometric Mark + Custom Pure-Path Geometric Wordmark (`ADM`)  
**Construction:** Strict 0° / 45° / 90° modular geometry on a 256 × 256 grid (`40u` limb thickness, `24u` vertical / `17u` normal separation, `20u` central conduit channel). Zero live `<text>`, zero filters, zero embedded bitmaps.

---

## 1. Colour Palette

Restrained architectural monochrome paired with one focal Rust accent (~18% surface area, reserved exclusively for the central payload diamond).

| Role | Token | HEX | RGB | CMYK | Pantone (approx.) | Usage |
|---|---|---|---|---|---|---|
| **Obsidian Ink** | `--brand-ink` | `#0A0A09` | `10, 10, 9` | `72, 66, 65, 86` | Black 6 C | Light-mode wings, wordmark, dark app icon tiles |
| **Paper White** | `--brand-paper` | `#F2F2EE` | `242, 242, 238` | `4, 3, 6, 0` | Warm Gray 1 C | Dark-mode wings, wordmark, light canvas |
| **Rust Signal** | `--brand-rust` (light) | `#D95525` | `217, 85, 37` | `8, 76, 94, 1` | 1665 C | Payload diamond on light backgrounds (`3.85:1`) |
| **Rust Glow** | `--brand-rust` (dark) | `#E86232` | `232, 98, 50` | `4, 72, 88, 0` | 1655 C | Payload diamond on dark backgrounds & app tiles (`6.0:1`) |

---

## 2. Master Files (`packaging/brand/masters/`)

- **Primary Symbols:** `symbol-color.svg` (light surfaces), `symbol-dark.svg` (dark surfaces)
- **Single-Colour & Reversed:** `symbol-black.svg`, `symbol-white.svg` (optically thinned by `2u` per edge to prevent white-on-black irradiation bloom), `symbol-mono-rust.svg`
- **Small-Size Optical Cut (16–24 px):** `symbol-small-16.svg` (opened `26–28u` channels for crisp favicon and system-tray rendering)
- **Lockups:** `horizontal-color.svg`, `horizontal-dark.svg`, `horizontal-black.svg`, `horizontal-white.svg`, `stacked-color.svg`, `stacked-dark.svg`
- **Standalone Wordmark:** `wordmark-black.svg`, `wordmark-white.svg`

---

## 3. Clearspace, Scale & Usage Rules

- **Minimum Clearspace (`1X`):** Equal to the height of the central payload diamond (`80u` on the `256` grid, or `31%` of symbol height) on all four sides. Keep text, strokes, and motion effects outside this boundary.
- **Minimum Sizes:**
  - Standard Symbol: `24 px` digital / `8 mm` print (`< 24 px` switches to `symbol-small-16.svg`)
  - Horizontal Lockup: `96 px` wide digital / `25 mm` print
- **Approved Backgrounds:** Solid Obsidian (`#0A0A09` / `#000000`) or Paper White (`#F2F2EE` / `#FFFFFF`). Use single-colour black or white on busy photography.
- **Usage Guardrails:** Keep the diamond as the sole coloured element; preserve exact 1:1 aspect ratio, 45° orientation, and locked symbol-to-wordmark spacing; avoid drop shadows, neon glows, gradients across the mark, or re-typesetting `ADM` in a stock system font.

---

## 4. Seven-Platform Icon Assets (`packaging/brand/platforms/`)

| Platform | Directory | Key Deliverables | Platform Specification |
|---|---|---|---|
| **Web / PWA** | `platforms/web/` (synced to `apps/web/public/`) | `favicon.svg`, `favicon.ico` (16/32/48), `apple-touch-icon.png` (180), `icon-192.png`, `icon-512.png`, `maskable-icon-512.png`, `site.webmanifest` | Small-size cut at 16/32 px; opaque 180 px touch icon; 56% safe zone on maskable tile |
| **macOS** | `platforms/macos/` (synced to `packaging/icons/adm.icns`) | `AppIcon.icns`, `icon-1024.png`, `AppIcon.iconset/` (10 sizes) | 824 × 824 continuous-curvature squircle inside 1024 × 1024 canvas (~9.8% HIG margin) |
| **Windows 11** | `platforms/windows/` (synced to `packaging/icons/adm.ico`) | `adm.ico` (16/24/32/48/64/128/256), MSIX `Square44/150/310`, `StoreLogo` (50), `Wide310x150Logo.png` | Small-size optical cut baked into 16/24/32 px ICO frames; opaque MSIX tiles |
| **Linux** | `platforms/linux/` (synced to `packaging/icons/adm.{svg,png}`) | `scalable/adm.svg`, `hicolor/{16..512}x{16..512}/apps/adm.png` | FreeDesktop hicolor theme layout with small-size cuts for 16/24/32 px |
| **Android** | `platforms/android/` | `adaptive/{background,foreground,monochrome}.{svg,png}` (432 px), `ic_launcher.xml`, `mipmap-{mdpi..xxxhdpi}`, `playstore-512.png` | 108 dp canvas with mark strictly inside 66 dp safe circle; Android 13+ monochrome layer |
| **iOS 18** | `platforms/ios/AppIcon.appiconset/` | `icon-1024.png`, `icon-1024-dark.png`, `icon-1024-tinted.png`, `Contents.json` | Strict opaque 8-bit RGB (`hasAlpha: no`) for Xcode 16 / App Store Connect |
| **HarmonyOS NEXT** | `platforms/harmonyos/` | `layered/{background,foreground}.png` (1024 px), `layered_image.json`, `appgallery-512.png`, `icon-1024-preview.png` | ArkUI layered icon format with 64% foreground safe zone for dynamic squircle parallax |

---

## 5. Brand Motion (`packaging/brand/animation/` & `apps/web`)

- **Technique:** Single Staggered Build-on (`1.65s` standalone reveal; `0.95s` compact web mount).
- **Choreography:** Rust payload diamond drops into the intake → dual concurrent lanes sweep inward along 45° rails → atomic merge chevron locks into place → custom `ADM` wordmark settles left-to-right → subtle `1.025 → 1.0` settle beat.
- **Accessibility & Fallbacks:** Respects `@media (prefers-reduced-motion: reduce)` by jumping directly to the static end frame (`animation/static-endframe.svg`).
- **Verification Harness:** `packaging/brand/animation/reveal.html` supports `?t=<seconds>` deterministic frame freezing and `?theme=light|dark`.
