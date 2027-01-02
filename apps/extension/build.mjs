#!/usr/bin/env node
// Builds dual Chromium MV3 (Chrome/Edge/Brave/Opera) and Firefox MV3 extension packages from shared core files.
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"

import { compileLocaleBundles, writeCompiledLocales } from "./scripts/locales_builder.mjs"

const extDir = path.dirname(fileURLToPath(import.meta.url))
const distDir = path.join(extDir, "dist")
const localesSrcDir = path.join(extDir, "locales")

const SHARED_FILES = [
  "background/capture_bridge.js",
  "background/endpoints.js",
  "background/index.js",
  "background/ipc_transport.js",
  "background/offer_manager.js",
  "background/post_cache.js",
  "background/proxy_helper.js",
  "background/refresh_session.js",
  "content/bulk_capture.js",
  "content/document.js",
  "content/enrichment_view.js",
  "content/index.js",
  "content/media_presentation.js",
  "content/mse_hook.js",
  "content/panel_model.js",
  "content/selection_bubble.js",
  "content/shadow_panel.js",
  "content/tailwind_css.js",
  "content/local_video.js",
  "media/browser_actions.js",
  "media/active_binding.js",
  "media/capture_engine.js",
  "media/filter.js",
  "media/rules_engine.js",
  "media/stream_pairing.js",
  "subtitles/bridge.js",
  "subtitles/downsub_session.js",
  "subtitles/panel_model.js",
  "subtitles/panel_renderer.js",
  "subtitles/sniffer.js",
  "ui/bulk_picker.html",
  "ui/bulk_picker.js",
  "ui/endpoint_panel.js",
  "ui/popup.html",
  "ui/popup.js",
  "ui/tailwind.css",
]

const localeBundles = compileLocaleBundles(localesSrcDir)
// Keep unpacked extension/_locales/ in sync for direct developer loading.
writeCompiledLocales(localeBundles, path.join(extDir, "_locales"))

function buildTarget(name, manifestFile) {
  const outDir = path.join(distDir, name)
  fs.rmSync(outDir, { recursive: true, force: true })
  fs.mkdirSync(outDir, { recursive: true })
  for (const file of SHARED_FILES) {
    const dest = path.join(outDir, file)
    fs.mkdirSync(path.dirname(dest), { recursive: true })
    fs.copyFileSync(path.join(extDir, file), dest)
  }
  writeCompiledLocales(localeBundles, path.join(outDir, "_locales"))
  fs.copyFileSync(path.join(extDir, manifestFile), path.join(outDir, "manifest.json"))
  console.log(`Built ${name} MV3 extension -> ${outDir}`)
}

buildTarget("chromium", "manifest.json")
buildTarget("firefox", "manifest.firefox.json")
