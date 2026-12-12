// Compiles modular per-language JSON files (`locales/<lang>/<module>.json`)
// into MV3-compliant `_locales/<lang>/messages.json` bundles.
import fs from "node:fs";
import path from "node:path";

function normalizeMessageEntry(locale, file, key, raw) {
  if (typeof raw === "string") {
    if (!raw.length) {
      throw new Error(`Empty message value at ${locale}/${file} -> "${key}"`);
    }
    return { message: raw };
  }
  if (raw && typeof raw === "object" && !Array.isArray(raw) && typeof raw.message === "string") {
    if (!raw.message.length) {
      throw new Error(`Empty message field at ${locale}/${file} -> "${key}"`);
    }
    return raw;
  }
  throw new Error(
    `Invalid message entry at ${locale}/${file} -> "${key}": expected string or { message: string }`
  );
}

/**
 * Reads all `<localesDir>/<lang>/<module>.json` files, validates duplicate keys
 * and cross-locale key parity, and returns a map `{ [lang]: messagesObject }`.
 */
export function compileLocaleBundles(localesDir) {
  const entries = fs
    .readdirSync(localesDir, { withFileTypes: true })
    .filter((d) => d.isDirectory() && !d.name.startsWith("."))
    .sort((a, b) => a.name.localeCompare(b.name));

  if (entries.length === 0) {
    throw new Error(`No locale directories found under ${localesDir}`);
  }

  const bundles = {};
  const keySets = {};

  for (const dirEntry of entries) {
    const locale = dirEntry.name;
    const langDir = path.join(localesDir, locale);
    const modFiles = fs
      .readdirSync(langDir, { withFileTypes: true })
      .filter((f) => f.isFile() && f.name.endsWith(".json") && f.name !== "meta.json")
      .map((f) => f.name)
      .sort();

    if (modFiles.length === 0) {
      throw new Error(`Locale directory "${locale}" has no module JSON files`);
    }

    const merged = {};
    const keyOrigin = new Map();

    for (const file of modFiles) {
      const fullPath = path.join(langDir, file);
      const parsed = JSON.parse(fs.readFileSync(fullPath, "utf8"));
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error(`Module file ${locale}/${file} must contain a JSON object`);
      }
      for (const [key, value] of Object.entries(parsed)) {
        if (keyOrigin.has(key)) {
          throw new Error(
            `Duplicate key "${key}" in locale "${locale}" (${keyOrigin.get(key)} and ${file})`
          );
        }
        keyOrigin.set(key, file);
        merged[key] = normalizeMessageEntry(locale, file, key, value);
      }
    }

    const ordered = {};
    for (const k of Object.keys(merged).sort()) {
      ordered[k] = merged[k];
    }
    bundles[locale] = ordered;
    keySets[locale] = new Set(Object.keys(ordered));
  }

  const localeNames = Object.keys(bundles);
  const refLocale = localeNames[0];
  const refKeys = keySets[refLocale];

  for (const locale of localeNames.slice(1)) {
    const curKeys = keySets[locale];
    const missing = [...refKeys].filter((k) => !curKeys.has(k));
    const extra = [...curKeys].filter((k) => !refKeys.has(k));
    if (missing.length || extra.length) {
      throw new Error(
        `Locale key mismatch between "${refLocale}" and "${locale}": missing=[${missing.join(", ")}] extra=[${extra.join(", ")}]`
      );
    }
  }

  return bundles;
}

/**
 * Writes compiled `{ [lang]: messages }` bundles into `<outLocalesDir>/<lang>/messages.json`.
 */
export function writeCompiledLocales(bundles, outLocalesDir) {
  fs.rmSync(outLocalesDir, { recursive: true, force: true });
  fs.mkdirSync(outLocalesDir, { recursive: true });
  for (const [locale, messages] of Object.entries(bundles)) {
    const langOut = path.join(outLocalesDir, locale);
    fs.mkdirSync(langOut, { recursive: true });
    fs.writeFileSync(
      path.join(langOut, "messages.json"),
      `${JSON.stringify(messages, null, 2)}\n`,
      "utf8"
    );
  }
}
