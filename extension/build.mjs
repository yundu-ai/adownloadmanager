#!/usr/bin/env node
// Builds dual Chromium MV3 (Chrome/Edge/Brave/Opera) and Firefox MV3 extension packages from shared core files.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compileLocaleBundles, writeCompiledLocales } from "./locales_builder.mjs";

const extDir = path.dirname(fileURLToPath(import.meta.url));
const distDir = path.join(extDir, "dist");
const localesSrcDir = path.join(extDir, "locales");

const SHARED_FILES = [
  "background.js",
  "bulk_capture.js",
  "bulk_picker.html",
  "bulk_picker.js",
  "content.js",
  "document.js",
  "downsub_session.js",
  "ipc_transport.js",
  "media_filter.js",
  "offer_manager.js",
  "panel_model.js",
  "popup.html",
  "popup.js",
  "post_cache.js",
  "proxy_helper.js",
  "refresh_session.js",
  "rules_engine.js",
  "selection_bubble.js",
  "shadow_panel.js",
  "stream_pairing.js",
  "subtitle_bridge.js",
  "subtitle_panel_model.js",
  "subtitle_panel_renderer.js",
  "subtitle_sniffer.js",
];

const localeBundles = compileLocaleBundles(localesSrcDir);
// Keep unpacked extension/_locales/ in sync for direct developer loading.
writeCompiledLocales(localeBundles, path.join(extDir, "_locales"));

function buildTarget(name, manifestFile) {
  const outDir = path.join(distDir, name);
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });
  for (const file of SHARED_FILES) {
    fs.copyFileSync(path.join(extDir, file), path.join(outDir, file));
  }
  writeCompiledLocales(localeBundles, path.join(outDir, "_locales"));
  fs.copyFileSync(path.join(extDir, manifestFile), path.join(outDir, "manifest.json"));
  console.log(`Built ${name} MV3 extension -> ${outDir}`);
}

buildTarget("chromium", "manifest.json");
buildTarget("firefox", "manifest.firefox.json");
