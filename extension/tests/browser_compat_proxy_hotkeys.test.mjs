import { describe, it } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const rules = require("../media/rules_engine.js");
const bulk = require("../content/bulk_capture.js");
const offer = require("../background/offer_manager.js");
const proxyHelper = require("../background/proxy_helper.js");
const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

describe("ADM Extension Ticket 10: Opera, URL Exclusions, Dual Hotkeys, Proxy & Popup Controls", () => {
  it("detects Opera, Edge, Firefox, Brave, and Chrome from UA/capabilities", () => {
    assert.equal(
      rules.detectBrowserName(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 OPR/114.0.0.0",
        false
      ),
      "opera"
    );
    assert.equal(
      rules.detectBrowserName(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0",
        false
      ),
      "edge"
    );
    assert.equal(
      rules.detectBrowserName(
        "Mozilla/5.0 (X11; Linux x86_64; rv:131.0) Gecko/20100101 Firefox/131.0",
        false
      ),
      "firefox"
    );
    assert.equal(
      rules.detectBrowserName(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36",
        true
      ),
      "brave"
    );
    assert.equal(
      rules.detectBrowserName(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36",
        false
      ),
      "chrome"
    );
  });

  it("matches both legacy domain exclusions and URL path wildcard exclusion rules", () => {
    const patterns = [
      "legacy.example.org",
      "*.update.microsoft.com",
      "https://host.example.com/path/*.bin",
      "*.example.com/private/*",
      "*/ads/*.mp4",
      "https://files.example.net/v1/chunk?.dat",
      "https://special.test/dir+(1)/item[a].zip",
    ];

    // Legacy domain-only backwards compatibility
    assert.equal(rules.isExcludedUrl("https://legacy.example.org/file.zip", patterns), true);
    assert.equal(rules.isExcludedUrl("https://sub.update.microsoft.com/patch.cab", patterns), true);
    assert.equal(rules.isExcludedUrl("https://update.microsoft.com/patch.cab", patterns), false);

    // Full URL with scheme + host + path wildcard
    assert.equal(rules.isExcludedUrl("https://host.example.com/path/app.bin", patterns), true);
    assert.equal(rules.isExcludedUrl("HTTPS://HOST.EXAMPLE.COM/path/app.bin?token=abc", patterns), true);
    assert.equal(rules.isExcludedUrl("http://host.example.com/path/app.bin", patterns), false);
    assert.equal(rules.isExcludedUrl("https://host.example.com/PATH/app.bin", patterns), false);
    assert.equal(rules.isExcludedUrl("https://host.example.com/path/app.bin.zip", patterns), false);

    // Host wildcard + path wildcard (without scheme)
    assert.equal(rules.isExcludedUrl("https://cdn.example.com/private/secret.pdf", patterns), true);
    assert.equal(rules.isExcludedUrl("http://a.b.example.com/private/dir/doc.zip", patterns), true);
    assert.equal(rules.isExcludedUrl("https://example.com/private/secret.pdf", patterns), false);
    assert.equal(rules.isExcludedUrl("https://evil-example.com/private/secret.pdf", patterns), false);
    assert.equal(rules.isExcludedUrl("https://cdn.example.com/public/doc.pdf", patterns), false);

    // Any-host path wildcard
    assert.equal(rules.isExcludedUrl("https://media.site.io/v2/ads/promo.mp4", patterns), true);
    assert.equal(rules.isExcludedUrl("https://media.site.io/ads/intro.mp4?hd=1", patterns), true);
    assert.equal(rules.isExcludedUrl("https://media.site.io/videos/movie.mp4", patterns), false);

    // Single-character '?' wildcard
    assert.equal(rules.isExcludedUrl("https://files.example.net/v1/chunk7.dat", patterns), true);
    assert.equal(rules.isExcludedUrl("https://files.example.net/v1/chunk12.dat", patterns), false);

    // Regex metacharacters in literal paths are escaped safely
    assert.equal(rules.isExcludedUrl("https://special.test/dir+(1)/item[a].zip", patterns), true);
    assert.equal(rules.isExcludedUrl("https://special.test/dir1/itema.zip", patterns), false);

    // Invalid or empty URL never throws
    assert.equal(rules.isExcludedUrl("", patterns), false);
    assert.equal(rules.isExcludedUrl("not-a-valid-url", patterns), false);
  });

  it("evaluates customizable dual hotkeys including Ins/Del keys and specificity precedence", () => {
    // Default Alt+Shift (force) beats subset Alt (bypass)
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: true }, "Alt+Shift", "Alt"),
      "force"
    );
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: false }, "Alt+Shift", "Alt"),
      "suppress"
    );
    // Unrelated Ctrl+Alt does not accidentally trigger plain Alt bypass
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, ctrlKey: true }, "Alt+Shift", "Alt"),
      "normal"
    );

    // Reverse specificity: more-specific bypass combo (Alt+Shift) beats subset force combo (Alt)
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: true }, "Alt", "Alt+Shift"),
      "suppress"
    );
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true, shiftKey: false }, "Alt", "Alt+Shift"),
      "force"
    );

    // Custom modifier combos
    assert.equal(
      bulk.evaluateModifierHotkeys({ ctrlKey: true, shiftKey: true }, "Ctrl+Shift", "Ctrl+Alt"),
      "force"
    );
    assert.equal(
      bulk.evaluateModifierHotkeys({ ctrlKey: true, altKey: true }, "Ctrl+Shift", "Ctrl+Alt"),
      "suppress"
    );

    // Single non-modifier keys (Ins/Insert and Del/Delete) via event.key or tracked pressedKeys
    assert.equal(bulk.evaluateModifierHotkeys({ key: "Insert" }, "Ins", "Del"), "force");
    assert.equal(
      bulk.evaluateModifierHotkeys({ pressedKeys: new Set(["Insert"]) }, "Insert", "Delete"),
      "force"
    );
    assert.equal(bulk.evaluateModifierHotkeys({ key: "Delete" }, "Ins", "Del"), "suppress");
    assert.equal(
      bulk.evaluateModifierHotkeys({ pressedKeys: new Set(["Delete"]) }, "Ins", "Del"),
      "suppress"
    );

    // Modifier + non-modifier combo beats plain modifier subset
    assert.equal(
      bulk.evaluateModifierHotkeys(
        { altKey: true, pressedKeys: new Set(["Insert"]) },
        "Alt+Insert",
        "Alt"
      ),
      "force"
    );

    // Explicitly disabled hotkey never matches
    assert.equal(
      bulk.evaluateModifierHotkeys({ altKey: true }, "Alt+Shift", "none"),
      "normal"
    );
  });

  it("applies dual hotkeys and media_panel from Welcome/ConfigUpdated messages", () => {
    const state = {
      captureExtensions: new Set(["zip"]),
      excludedDomains: [],
      siteRules: [],
      mediaAutoBestQuality: false,
      forceCaptureHotkey: "Alt+Shift",
      bypassCaptureHotkey: "Alt",
      mediaPanel: null,
    };
    rules.applyConfigUpdate(state, {
      type: "config_updated",
      capture_extensions: ["zip", "mp4"],
      excluded_domains: ["https://host/path/*.bin"],
      force_capture_hotkey: "Insert",
      bypass_capture_hotkey: "Delete",
      media_panel: {
        custom_extensions: ["mp4", "mp3", "vtt"],
        min_size_kb: 1024,
        excluded_domains: ["ads.example.com"],
        capture_audio_players: false,
        show_selection_bubble: true,
      },
    });
    assert.equal(state.forceCaptureHotkey, "Insert");
    assert.equal(state.bypassCaptureHotkey, "Delete");
    assert.equal(state.mediaPanel.min_size_kb, 1024);
    assert.deepEqual(state.mediaPanel.custom_extensions, ["mp4", "mp3", "vtt"]);
    assert.equal(state.mediaPanel.capture_audio_players, false);
  });

  it("extracts proxy_override from browser proxy settings and honors bypassList", async () => {
    // Direct & system modes
    assert.equal(
      proxyHelper.formatProxyOverride({ mode: "direct" }, "https://dl.example.com/a.zip"),
      "direct"
    );
    assert.equal(
      proxyHelper.formatProxyOverride({ mode: "system" }, "https://dl.example.com/a.zip"),
      null
    );
    assert.equal(
      proxyHelper.formatProxyOverride({ mode: "auto_detect" }, "https://dl.example.com/a.zip"),
      null
    );

    // Fixed servers: singleProxy + protocol-specific + bypassList
    const fixedCfg = {
      mode: "fixed_servers",
      rules: {
        proxyForHttp: { scheme: "http", host: "127.0.0.1", port: 8080 },
        proxyForHttps: { scheme: "http", host: "127.0.0.1", port: 8443 },
        fallbackProxy: { scheme: "socks5", host: "127.0.0.1", port: 1080 },
        bypassList: ["<local>", "*.internal.corp", ".corp.local", "direct.example.org"],
      },
    };
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "https://cdn.example.com/file.iso"),
      "http://127.0.0.1:8443"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "http://cdn.example.com/file.iso"),
      "http://127.0.0.1:8080"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "ftp://mirror.example.com/file.iso"),
      "socks5h://127.0.0.1:1080"
    );
    // Bypassed URLs return "direct"
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "https://app.internal.corp/pkg.zip"),
      "direct"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "https://git.corp.local/archive.tar.gz"),
      "direct"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "https://direct.example.org/file.bin"),
      "direct"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(fixedCfg, "http://intranet/file.bin"),
      "direct"
    );

    // PAC script URL & inline data
    assert.equal(
      proxyHelper.formatProxyOverride(
        { mode: "pac_script", pacScript: { url: "https://corp.local/proxy.pac" } },
        "https://dl.example.com/a.zip"
      ),
      "pac:https://corp.local/proxy.pac"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(
        {
          mode: "pac_script",
          pacScript: { data: 'function FindProxyForURL() { return "DIRECT"; }' },
        },
        "https://dl.example.com/a.zip"
      ),
      'pac_data:function FindProxyForURL() { return "DIRECT"; }'
    );

    // Firefox proxy.settings format compatibility
    assert.equal(
      proxyHelper.formatProxyOverride(
        {
          proxyType: "manual",
          http: "127.0.0.1:7890",
          ssl: "127.0.0.1:7891",
          passthrough: "localhost, .internal.lan",
        },
        "https://dl.example.com/a.zip"
      ),
      "http://127.0.0.1:7891"
    );
    assert.equal(
      proxyHelper.formatProxyOverride(
        {
          proxyType: "manual",
          ssl: "127.0.0.1:7891",
          passthrough: "localhost, .internal.lan",
        },
        "https://nas.internal.lan/a.zip"
      ),
      "direct"
    );

    // Adapter gracefully returns null when proxy API is missing or throws
    assert.equal(await proxyHelper.detectProxyOverrideForUrl("https://ex.test/a.zip", null), null);
    assert.equal(
      await proxyHelper.detectProxyOverrideForUrl("https://ex.test/a.zip", {
        settings: {
          get() {
            throw new Error("permission denied");
          },
        },
      }),
      null
    );
    assert.equal(
      await proxyHelper.detectProxyOverrideForUrl("https://ex.test/a.zip", {
        settings: {
          get(_details, cb) {
            cb({ value: { mode: "fixed_servers", rules: { singleProxy: { scheme: "http", host: "127.0.0.1", port: 9000 } } } });
          },
        },
      }),
      "http://127.0.0.1:9000"
    );

    // buildOfferDownloadPayload attaches proxy_override cleanly onto offer_download
    const offerPayload = offer.buildOfferDownloadPayload(
      { id: 7, url: "https://ex.test/pkg.zip", filename: "pkg.zip", fileSize: 1024 },
      { cookies: "sid=1", proxyOverride: "http://127.0.0.1:9000", postEntry: null, userAgent: "ADMTest" }
    );
    assert.equal(offerPayload.type, "offer_download");
    assert.equal(offerPayload.proxy_override, "http://127.0.0.1:9000");
  });

  it("persists Popup global capture toggle across restarts and formats media picker selections", async () => {
    // Capture toggle storage persistence
    const backing = {};
    const mockStorage = {
      async get(defaults) {
        return { ...defaults, ...backing };
      },
      async set(obj) {
        Object.assign(backing, obj);
      },
    };
    assert.equal(await offer.loadCaptureEnabled(mockStorage), true);
    await offer.saveCaptureEnabled(false, mockStorage);
    assert.equal(await offer.loadCaptureEnabled(mockStorage), false);
    await offer.saveCaptureEnabled(true, mockStorage);
    assert.equal(await offer.loadCaptureEnabled(mockStorage), true);

    // Popup media variant / audio / subtitle / audio-only model
    const probe = {
      manifest_url: "https://cdn.example.com/master.m3u8",
      suggested_title: "Keynote.mp4",
      is_drm_protected: false,
      video_variants: [
        { id: "v1080", label: "1080p · 5.0 Mbps [avc1]", estimated_bytes: 80 * 1024 * 1024 },
        { id: "v720", label: "720p · 2.5 Mbps [avc1]", estimated_bytes: 40 * 1024 * 1024 },
      ],
      audio_tracks: [
        { id: "a_zh", label: "zh — 128 kbps [mp4a]" },
        { id: "a_en", label: "en — 128 kbps [mp4a]" },
      ],
      subtitle_tracks: [{ id: "s_zh", label: "zh — WebVTT" }],
    };
    const model = rules.buildPopupMediaPickerModel(probe, null);
    assert.equal(model.drmProtected, false);
    assert.equal(model.videoVariants.length, 2);
    assert.match(model.videoVariants[0].label, /1080p.*80\.0 MB/);
    assert.equal(model.audioTracks.length, 2);
    assert.equal(model.subtitleTracks.length, 1);

    const videoSel = rules.buildPopupMediaSelection(model, {
      videoId: "v720",
      audioId: "a_en",
      subtitleId: "s_zh",
      audioOnly: false,
    });
    assert.deepEqual(videoSel, {
      video_id: "v720",
      audio_id: "a_en",
      subtitle_id: "s_zh",
      audio_only: false,
    });

    const audioOnlySel = rules.buildPopupMediaSelection(model, {
      videoId: "v720",
      audioId: "a_zh",
      subtitleId: "s_zh",
      audioOnly: true,
    });
    assert.deepEqual(audioOnlySel, {
      video_id: null,
      audio_id: "a_zh",
      subtitle_id: null,
      audio_only: true,
    });

    const drmModel = rules.buildPopupMediaPickerModel(
      {
        manifest_url: "https://cdn.example.com/drm.mpd",
        is_drm_protected: true,
        drm_message: "Widevine DRM",
      },
      null
    );
    assert.equal(drmModel.drmProtected, true);
    assert.equal(drmModel.videoVariants.length, 0);
  });

  it("declares proxy permission consistently across Chromium and Firefox manifests", () => {
    const chromeMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.json"), "utf8"));
    const ffMf = JSON.parse(fs.readFileSync(path.join(extDir, "manifest.firefox.json"), "utf8"));
    assert.ok(chromeMf.permissions.includes("proxy"));
    assert.ok(ffMf.permissions.includes("proxy"));
    assert.deepEqual(chromeMf.permissions, ffMf.permissions);
    assert.ok(ffMf.background.scripts.includes("background/proxy_helper.js"));
  });
});
