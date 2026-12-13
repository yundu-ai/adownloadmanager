import { describe, expect, it } from "vitest"

import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { compareSemverDesc, filterAndSortPluginSummaries } from "./plugins.js"

const fixtures: RegistryPluginSummary[] = [
  {
    id: "builtin.douyin",
    name: "Douyin Smart Naming",
    summary: "Extracts author and caption for Douyin videos",
    description: "Built-in naming plugin for douyin.com",
    author: "ADM Contributors",
    homepage: null,
    repositoryUrl: null,
    runtime: "js",
    capabilities: ["capture"],
    hostPatterns: ["douyin.com", "*.douyin.com"],
    latestVersion: "1.1.0",
    riskLevel: "safe",
    status: "published",
    isOfficial: true,
    downloadCount: 1420,
    updatedAt: "2026-12-10T00:00:00.000Z",
    downloadUrl: "/api/v1/plugins/builtin.douyin/download",
  },
  {
    id: "official.wasm-ffmpeg-post",
    name: "Wasm Post-Download Remuxer",
    summary: "Runs post-download media packaging via WIT component",
    description: "WebAssembly Component Model hook",
    author: "ADM Contributors",
    homepage: null,
    repositoryUrl: null,
    runtime: "wasm",
    capabilities: ["download_hooks"],
    hostPatterns: ["*"],
    latestVersion: "0.4.2",
    riskLevel: "review_required",
    status: "published",
    isOfficial: true,
    downloadCount: 530,
    updatedAt: "2026-12-12T00:00:00.000Z",
    downloadUrl: "/api/v1/plugins/official.wasm-ffmpeg-post/download",
  },
  {
    id: "community.draft-rule",
    name: "Unpublished Draft",
    summary: "Pending manual review",
    description: "Not published yet",
    author: "tester",
    homepage: null,
    repositoryUrl: null,
    runtime: "declarative",
    capabilities: ["capture"],
    hostPatterns: ["example.org"],
    latestVersion: "0.1.0",
    riskLevel: "review_required",
    status: "pending_review",
    isOfficial: false,
    downloadCount: 0,
    updatedAt: "2026-12-13T00:00:00.000Z",
    downloadUrl: "/api/v1/plugins/community.draft-rule/download",
  },
]

describe("@adm/db plugin query helpers", () => {
  it("sorts semver strings descending", () => {
    const versions = ["0.9.0", "1.10.0", "1.2.4", "1.2.10"]
    expect(versions.toSorted(compareSemverDesc)).toEqual(["1.10.0", "1.2.10", "1.2.4", "0.9.0"])
  })

  it("filters published plugins by runtime, capability, risk, and domain query", () => {
    expect(filterAndSortPluginSummaries(fixtures, {}).map((p) => p.id)).toEqual([
      "builtin.douyin",
      "official.wasm-ffmpeg-post",
    ])

    expect(filterAndSortPluginSummaries(fixtures, { runtime: "wasm" }).map((p) => p.id)).toEqual([
      "official.wasm-ffmpeg-post",
    ])

    expect(filterAndSortPluginSummaries(fixtures, { q: "douyin.com" }).map((p) => p.id)).toEqual(["builtin.douyin"])

    expect(
      filterAndSortPluginSummaries(fixtures, { risk: "review_required", sort: "updated" }).map((p) => p.id),
    ).toEqual(["official.wasm-ffmpeg-post"])
  })
})
