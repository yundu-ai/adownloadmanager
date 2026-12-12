import { describe, it } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const bulk = require("./bulk_capture.js");
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

describe("ADM Bulk Link Capture, Hotkeys & Firefox MV3 (Ticket 16)", () => {
  it("extracts, resolves, classifies, and deduplicates links from selection or full page", () => {
    const raw = [
      { href: "/files/archive-1.zip", text: "Archive 1" },
      { href: "https://cdn.example.com/files/archive-1.zip", text: "Duplicate" },
      { href: "../docs/manual.pdf?v=2", text: "Manual" },
      { href: "https://media.example.com/clip.mp4", kind: "video" },
      { href: "ftp://mirror.example.org/pub/disk.iso", text: "ISO" },
      { href: "javascript:void(0)", text: "Ignored" },
      { href: "mailto:admin@example.com", text: "Mail" },
      { href: "#top", text: "Anchor" },
    ];
    const links = bulk.extractLinksFromEntries(raw, "https://cdn.example.com/downloads/index.html");
    assert.equal(links.length, 4);
    assert.equal(links[0].url, "https://cdn.example.com/files/archive-1.zip");
    assert.equal(links[0].ext, "zip");
    assert.equal(links[0].category, "archive");
    assert.equal(links[1].url, "https://cdn.example.com/docs/manual.pdf?v=2");
    assert.equal(links[1].category, "document");
    assert.equal(links[2].category, "video");
    assert.equal(links[3].url, "ftp://mirror.example.org/pub/disk.iso");
  });

  it("filters links by extension, keyword, and category", () => {
    const links = bulk.extractLinksFromEntries(
      [
        { href: "https://ex.test/alpha_2026.zip", text: "Alpha Pack" },
        { href: "https://ex.test/beta_2026.pdf", text: "Beta Guide" },
        { href: "https://ex.test/gamma_trailer.mp4", text: "Trailer" },
      ],
      "https://ex.test/"
    );

    const byExt = bulk.filterCapturedLinks(links, { extensions: [".ZIP", "pdf"] });
    assert.equal(byExt.length, 2);

    const byKw = bulk.filterCapturedLinks(links, { keyword: "trailer" });
    assert.equal(byKw.length, 1);
    assert.equal(byKw[0].filename, "gamma_trailer.mp4");

    const byCat = bulk.filterCapturedLinks(links, { category: "archive" });
    assert.equal(byCat.length, 1);
    assert.equal(byCat[0].ext, "zip");
  });

  it("evaluates Alt/Option suppression and customizable force-capture hotkeys", () => {
    // Plain Alt / Option suppresses ADM interception.
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: false, ctrlKey: false, metaKey: false }),
      "suppress"
    );
    // Default Alt+Shift (macOS Option+Shift) forces ADM interception (not suppressed!).
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: true, ctrlKey: false, metaKey: false }, "Alt+Shift"),
      "force"
    );
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: true, ctrlKey: false, metaKey: false }, "Option+Shift"),
      "force"
    );
    // Custom Ctrl+Shift force-capture combo.
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: false, shiftKey: true, ctrlKey: true, metaKey: false }, "Ctrl+Shift"),
      "force"
    );
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: false, shiftKey: false, ctrlKey: false, metaKey: false }),
      "normal"
    );
  });

  it("builds valid batch_download_files protocol message for target queue", () => {
    const msg = bulk.buildBatchSubmitMessage(
      [
        { url: "https://ex.test/a.zip", filename: "a.zip" },
        { url: "https://ex.test/b.pdf", filename: "b.pdf" },
      ],
      {
        queueId: "night",
        referer: "https://ex.test/list",
        cookies: "sid=123",
        userAgent: "TestUA/1.0",
      }
    );
    assert.equal(msg.type, "batch_download_files");
    assert.equal(msg.queue_id, "night");
    assert.equal(msg.items.length, 2);
    assert.equal(msg.items[0].referer, "https://ex.test/list");
    assert.equal(msg.items[0].cookies, "sid=123");
    assert.equal(msg.items[1].filename, "b.pdf");
  });

  it("ships consistent Chromium MV3 and Firefox MV3 manifests", () => {
    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"));
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"));

    assert.equal(chromeMf.manifest_version, 3);
    assert.equal(ffMf.manifest_version, 3);
    assert.equal(chromeMf.background.service_worker, "background/index.js");
    assert.ok(Array.isArray(ffMf.background.scripts));
    assert.ok(ffMf.background.scripts.includes("background/index.js"));
    assert.equal(ffMf.browser_specific_settings.gecko.id, "adm@adownloadmanager.local");
    assert.deepEqual(chromeMf.permissions, ffMf.permissions);
    assert.deepEqual(chromeMf.content_scripts[0].js, ffMf.content_scripts[0].js);
  });
});
