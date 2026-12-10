#!/usr/bin/env node
// Builds dual Chromium MV3 (Chrome/Edge/Brave) and Firefox MV3 extension packages from shared core files.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const extDir = path.dirname(fileURLToPath(import.meta.url));
const distDir = path.join(extDir, "dist");

const SHARED_FILES = [
  "background.js",
  "bulk_capture.js",
  "bulk_picker.html",
  "bulk_picker.js",
  "content.js",
  "document.js",
  "ipc_transport.js",
  "offer_manager.js",
  "popup.html",
  "popup.js",
  "post_cache.js",
  "rules_engine.js",
  "shadow_panel.js",
];

function copyDirRecursive(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const s = path.join(src, entry.name);
    const d = path.join(dst, entry.name);
    if (entry.isDirectory()) copyDirRecursive(s, d);
    else fs.copyFileSync(s, d);
  }
}

function buildTarget(name, manifestFile) {
  const outDir = path.join(distDir, name);
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });
  for (const file of SHARED_FILES) {
    fs.copyFileSync(path.join(extDir, file), path.join(outDir, file));
  }
  copyDirRecursive(path.join(extDir, "_locales"), path.join(outDir, "_locales"));
  fs.copyFileSync(path.join(extDir, manifestFile), path.join(outDir, "manifest.json"));
  console.log(`Built ${name} MV3 extension -> ${outDir}`);
}

buildTarget("chromium", "manifest.json");
buildTarget("firefox", "manifest.firefox.json");
