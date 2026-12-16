import { describe, expect, it } from "vitest"

import { D1_ARCHIVE_CHUNK_BYTES, reassembleArchiveFromBase64Chunks, splitArchiveIntoBase64Chunks } from "./archives.js"

describe("@adm/db archive chunking", () => {
  it("round-trips multi-chunk binary archives identically", () => {
    const original = new Uint8Array(1025)
    for (let i = 0; i < original.byteLength; i++) {
      original[i] = (i * 73 + 19) & 0xff
    }

    const chunks = splitArchiveIntoBase64Chunks(original, 256)
    expect(chunks.length).toBe(5)

    const restored = reassembleArchiveFromBase64Chunks(chunks)
    expect(restored.byteLength).toBe(original.byteLength)
    expect(Array.from(restored)).toEqual(Array.from(original))
  })

  it("keeps default base64 chunk payload under D1 1 MiB statement limit", () => {
    const sample = new Uint8Array(D1_ARCHIVE_CHUNK_BYTES + 17)
    sample.fill(0xab)
    const chunks = splitArchiveIntoBase64Chunks(sample)
    expect(chunks.length).toBe(2)
    expect(chunks[0]?.length).toBeLessThan(600 * 1024)
    expect(reassembleArchiveFromBase64Chunks(chunks).byteLength).toBe(sample.byteLength)
  })
})
