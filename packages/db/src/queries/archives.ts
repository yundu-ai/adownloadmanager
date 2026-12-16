import { Buffer } from "node:buffer"

import { asc, eq } from "drizzle-orm"

import type { AdmDatabase } from "../client.js"
import { pluginArchiveChunks } from "../schema.js"

/**
 * 384 KiB raw bytes -> 512 KiB base64 text per row, keeping every statement
 * well under Cloudflare D1's 1 MiB bound-parameter / SQL statement limit.
 */
export const D1_ARCHIVE_CHUNK_BYTES = 384 * 1024

export interface StoredPluginArchive {
  bytes: Uint8Array<ArrayBuffer>
  sha256: string
  sizeBytes: number
}

export function splitArchiveIntoBase64Chunks(bytes: Uint8Array, chunkBytes: number = D1_ARCHIVE_CHUNK_BYTES): string[] {
  if (chunkBytes <= 0) {
    throw new Error("chunkBytes must be positive.")
  }
  if (bytes.byteLength === 0) {
    return [""]
  }

  const chunks: string[] = []
  for (let offset = 0; offset < bytes.byteLength; offset += chunkBytes) {
    const slice = bytes.subarray(offset, Math.min(offset + chunkBytes, bytes.byteLength))
    chunks.push(Buffer.from(slice.buffer, slice.byteOffset, slice.byteLength).toString("base64"))
  }
  return chunks
}

export function reassembleArchiveFromBase64Chunks(chunks: readonly string[]): Uint8Array<ArrayBuffer> {
  const decoded = chunks.map((chunk) => Buffer.from(chunk, "base64"))
  let totalLength = 0
  for (const part of decoded) {
    totalLength += part.byteLength
  }

  const out = new Uint8Array(new ArrayBuffer(totalLength))
  let offset = 0
  for (const part of decoded) {
    out.set(part, offset)
    offset += part.byteLength
  }
  return out
}

export async function putPluginArchiveToD1(
  db: AdmDatabase,
  archiveKey: string,
  bytes: Uint8Array,
  sha256: string,
): Promise<void> {
  const chunks = splitArchiveIntoBase64Chunks(bytes)
  const nowIso = new Date().toISOString()

  const deleteQuery = db.delete(pluginArchiveChunks).where(eq(pluginArchiveChunks.archiveKey, archiveKey))
  const insertQueries = chunks.map((chunkBase64, chunkIndex) =>
    db.insert(pluginArchiveChunks).values({
      archiveKey,
      chunkIndex,
      chunkCount: chunks.length,
      chunkBase64,
      sha256,
      totalBytes: bytes.byteLength,
      createdAt: nowIso,
    }),
  )

  await db.batch([deleteQuery, ...insertQueries])
}

export async function getPluginArchiveFromD1(db: AdmDatabase, archiveKey: string): Promise<StoredPluginArchive | null> {
  const rows = await db
    .select()
    .from(pluginArchiveChunks)
    .where(eq(pluginArchiveChunks.archiveKey, archiveKey))
    .orderBy(asc(pluginArchiveChunks.chunkIndex))

  const first = rows[0]
  if (!first || rows.length !== first.chunkCount) {
    return null
  }
  for (let i = 0; i < rows.length; i++) {
    if (rows[i]?.chunkIndex !== i) {
      return null
    }
  }

  const bytes = reassembleArchiveFromBase64Chunks(rows.map((row) => row.chunkBase64))
  return {
    bytes,
    sha256: first.sha256,
    sizeBytes: bytes.byteLength,
  }
}
