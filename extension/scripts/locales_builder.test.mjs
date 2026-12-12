import { describe, it } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compileLocaleBundles, writeCompiledLocales } from "./locales_builder.mjs";

const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function makeTempDir(prefix) {
  return fs.mkdtempSync(path.join(os.tmpdir(), prefix));
}

describe("ADM Extension Modular Locale Builder", () => {
  it("compiles extension/locales/* into matching MV3 messages.json bundles", () => {
    const bundles = compileLocaleBundles(path.join(extDir, "locales"));
    assert.deepEqual(Object.keys(bundles).sort(), ["en", "zh_CN"]);

    assert.equal(bundles.zh_CN.ext_name.message, "ADM 高速下载器集成模块");
    assert.equal(bundles.en.ext_name.message, "ADM Integration Module");
    assert.equal(bundles.zh_CN.ctx_download_with_adm.message, "使用 ADM 下载");
    assert.equal(bundles.en.popup_title.message, "ADM Downloader");

    // Verify generated _locales/<lang>/messages.json matches compiled bundles.
    for (const locale of Object.keys(bundles)) {
      const diskPath = path.join(extDir, "_locales", locale, "messages.json");
      const onDisk = JSON.parse(fs.readFileSync(diskPath, "utf8"));
      assert.deepEqual(onDisk, bundles[locale]);
    }
  });

  it("supports both shorthand strings and full MV3 message objects with placeholders", () => {
    const tmp = makeTempDir("adm-ext-loc-");
    try {
      const enDir = path.join(tmp, "en");
      fs.mkdirSync(enDir, { recursive: true });
      fs.writeFileSync(
        path.join(enDir, "popup.json"),
        JSON.stringify({
          simple_key: "Hello",
          rich_key: {
            message: "Queued $COUNT$ tasks",
            description: "Status text",
            placeholders: { count: { content: "$1" } },
          },
        })
      );

      const bundles = compileLocaleBundles(tmp);
      assert.deepEqual(bundles.en.simple_key, { message: "Hello" });
      assert.deepEqual(bundles.en.rich_key, {
        message: "Queued $COUNT$ tasks",
        description: "Status text",
        placeholders: { count: { content: "$1" } },
      });

      const outDir = path.join(tmp, "_locales");
      writeCompiledLocales(bundles, outDir);
      const written = JSON.parse(
        fs.readFileSync(path.join(outDir, "en", "messages.json"), "utf8")
      );
      assert.deepEqual(written, bundles.en);
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  });

  it("rejects duplicate keys across modules within the same locale", () => {
    const tmp = makeTempDir("adm-ext-dup-");
    try {
      const enDir = path.join(tmp, "en");
      fs.mkdirSync(enDir, { recursive: true });
      fs.writeFileSync(path.join(enDir, "a.json"), JSON.stringify({ dup_key: "A" }));
      fs.writeFileSync(path.join(enDir, "b.json"), JSON.stringify({ dup_key: "B" }));

      assert.throws(() => compileLocaleBundles(tmp), /Duplicate key "dup_key"/);
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  });

  it("rejects cross-locale key mismatches", () => {
    const tmp = makeTempDir("adm-ext-mismatch-");
    try {
      fs.mkdirSync(path.join(tmp, "en"), { recursive: true });
      fs.mkdirSync(path.join(tmp, "zh_CN"), { recursive: true });
      fs.writeFileSync(
        path.join(tmp, "en", "popup.json"),
        JSON.stringify({ k1: "One", k2: "Two" })
      );
      fs.writeFileSync(
        path.join(tmp, "zh_CN", "popup.json"),
        JSON.stringify({ k1: "一" })
      );

      assert.throws(() => compileLocaleBundles(tmp), /Locale key mismatch.*missing=\[k2\]/);
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  });
});
