import { type Schema, Validator } from "@cfworker/json-schema"

import { MANIFEST_SCHEMA } from "./generated/schemas.js"
import type { ManifestValidationIssue, ManifestValidationResult, PluginManifest } from "./types.js"

// Draft 2020-12 pure-interpreter validator: zero eval/new Function, safe on Cloudflare Workers.
const manifestValidator = new Validator(MANIFEST_SCHEMA as unknown as Schema, "2020-12", false)

export function validatePluginManifest(input: unknown): ManifestValidationResult {
  if (input === null || typeof input !== "object" || Array.isArray(input)) {
    return {
      valid: false,
      manifest: null,
      issues: [
        {
          instanceLocation: "#",
          keywordLocation: "#/type",
          error: "Manifest must be a JSON object.",
        },
      ],
    }
  }

  const result = manifestValidator.validate(input)
  if (!result.valid) {
    const issues: ManifestValidationIssue[] = result.errors.map((err) => ({
      instanceLocation: err.instanceLocation || "#",
      keywordLocation: err.keywordLocation || "#",
      error: err.error,
    }))
    return {
      valid: false,
      manifest: null,
      issues,
    }
  }

  return {
    valid: true,
    manifest: input as PluginManifest,
    issues: [],
  }
}

export function parseAndValidateManifestJson(rawJson: string): ManifestValidationResult {
  let parsed: unknown
  try {
    parsed = JSON.parse(rawJson)
  } catch (error) {
    return {
      valid: false,
      manifest: null,
      issues: [
        {
          instanceLocation: "#",
          keywordLocation: "#/json",
          error: error instanceof Error ? `Invalid JSON: ${error.message}` : "Invalid JSON syntax.",
        },
      ],
    }
  }
  return validatePluginManifest(parsed)
}
