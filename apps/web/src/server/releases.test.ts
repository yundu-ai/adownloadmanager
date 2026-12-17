import * as fc from "fast-check"
import { describe, expect, it, vi } from "vitest"

vi.mock("./runtime", () => ({
  getWorkerEnv: () => ({}),
}))

import { parseExpandedAssetsHtml, summarizeNotes, toReleaseAsset } from "./releases"

describe("P-20: releases asset classification, note summarization, and HTML extraction", () => {
  it("classifies release assets deterministically and case-insensitively with strict platform/portable rules", async () => {
    const extArb = fc.constantFrom(
      ".dmg",
      ".DMG",
      ".exe",
      ".EXE",
      ".zip",
      ".ZIP",
      ".deb",
      ".DEB",
      ".AppImage",
      ".appimage",
      ".tar.gz",
      ".sha256",
    )
    const tokenArb = fc.constantFrom(
      "adm",
      "ADM",
      "arm64",
      "ARM64",
      "x64",
      "portable",
      "Portable",
      "linux",
      "win",
      "1.2.3",
    )
    const nameArb = fc
      .tuple(fc.array(tokenArb, { minLength: 1, maxLength: 4 }), extArb)
      .map(([parts, ext]) => `${parts.join("-")}${ext}`)

    await fc.assert(
      fc.property(nameArb, fc.stringMatching(/^[0-9]{1,3}\.[0-9] MB$/), (name, sizeLabel) => {
        const url = `https://github.com/adm/app/releases/download/v1.0.0/${encodeURIComponent(name)}`
        const a1 = toReleaseAsset(name, url, sizeLabel)
        const a2 = toReleaseAsset(name, url, sizeLabel)
        expect(a1).toEqual(a2)

        const lowerAsset = toReleaseAsset(name.toLowerCase(), url, sizeLabel)
        const upperAsset = toReleaseAsset(name.toUpperCase(), url, sizeLabel)
        expect(lowerAsset?.platform ?? null).toBe(a1?.platform ?? null)
        expect(upperAsset?.platform ?? null).toBe(a1?.platform ?? null)
        expect(lowerAsset?.portable ?? null).toBe(a1?.portable ?? null)
        expect(upperAsset?.portable ?? null).toBe(a1?.portable ?? null)

        const lower = name.toLowerCase()
        if (lower.endsWith(".dmg") && lower.includes("arm64")) {
          expect(a1?.platform).toBe("macos-arm64")
        }
        if (lower.endsWith(".zip") && !lower.includes("portable")) {
          expect(a1).toBeNull()
        }
        if (a1) {
          const expectedPortable = (lower.endsWith(".zip") && lower.includes("portable")) || lower.endsWith(".appimage")
          expect(a1.portable).toBe(expectedPortable)
        }
      }),
      { numRuns: 200 },
    )
  })

  it("summarizes release notes to at most 6 non-empty lines with no leading heading or list markers", async () => {
    const lineArb = fc.oneof(
      fc.string({ maxLength: 80 }),
      fc
        .tuple(
          fc.constantFrom("", " ", "  ", "# ", "## ", "- ", "* ", "  - ", "  * ", "- - ", "* * "),
          fc.string({ maxLength: 40 }),
        )
        .map(([prefix, text]) => `${prefix}${text}`),
    )

    await fc.assert(
      fc.property(
        fc.option(
          fc.array(lineArb, { maxLength: 20 }).map((l) => l.join("\n")),
          { nil: undefined },
        ),
        (body) => {
          const notes = summarizeNotes(body)
          expect(notes.length).toBeLessThanOrEqual(6)
          for (const line of notes) {
            expect(line.length).toBeGreaterThan(0)
            expect(line.startsWith("#")).toBe(false)
            expect(line.startsWith("- ")).toBe(false)
            expect(line.startsWith("* ")).toBe(false)
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it("extracts expanded_assets HTML into https://github.com URLs with exact URI-decoded filenames", async () => {
    const validNameArb = fc.oneof(
      fc.stringMatching(/^[a-zA-Z0-9._ -]{1,20}$/).map((s) => `${s.trim() || "adm"}-arm64.dmg`),
      fc.stringMatching(/^[a-zA-Z0-9._ -]{1,20}$/).map((s) => `${s.trim() || "adm"}-x64.exe`),
      fc.stringMatching(/^[a-zA-Z0-9._ -]{1,20}$/).map((s) => `${s.trim() || "adm"}-portable.zip`),
      fc.stringMatching(/^[a-zA-Z0-9._ -]{1,20}$/).map((s) => `${s.trim() || "adm"}.deb`),
      fc.stringMatching(/^[a-zA-Z0-9._ -]{1,20}$/).map((s) => `${s.trim() || "adm"}.AppImage`),
    )
    const sizeArb = fc.constantFrom("12.4 MB", "850 KB", "1.2 GB", "512 Bytes")

    await fc.assert(
      fc.property(
        fc.array(fc.record({ name: validNameArb, size: sizeArb }), { minLength: 1, maxLength: 8 }),
        (items) => {
          const html = [
            "<ul>",
            ...items.map((item) => {
              const encoded = encodeURIComponent(item.name)
              return `<li><a href="/adm/app/releases/download/v1.0.0/${encoded}">${item.name}</a><span>${item.size}</span></li>`
            }),
            "</ul>",
          ].join("")

          const parsed = parseExpandedAssetsHtml(html)
          expect(parsed.length).toBe(items.length)
          parsed.forEach((asset, idx) => {
            const expected = items[idx]
            expect(expected).toBeDefined()
            expect(asset.downloadUrl.startsWith("https://github.com/")).toBe(true)
            expect(asset.filename).toBe(expected?.name)
            expect(asset.sizeLabel).toBe(expected?.size)
          })
        },
      ),
      { numRuns: 150 },
    )
  })
})
