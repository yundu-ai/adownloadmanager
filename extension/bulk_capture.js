// Pure-JS bulk link capture, filtering, and cross-platform modifier hotkey logic (Ticket 16).
(function (root) {
  const CATEGORY_EXTS = {
    video: new Set(["mp4", "mkv", "webm", "avi", "mov", "flv", "m4v", "ts", "m3u8", "mpd"]),
    audio: new Set(["mp3", "flac", "wav", "aac", "m4a", "ogg", "opus", "wma"]),
    archive: new Set(["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "iso", "img"]),
    document: new Set(["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub", "csv"]),
    image: new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"]),
    program: new Set(["exe", "msi", "dmg", "pkg", "apk", "deb", "rpm", "appimage"]),
  };

  function inferExtension(urlStr) {
    try {
      const u = new URL(urlStr);
      const seg = (u.pathname.split("/").pop() || "").trim();
      const dot = seg.lastIndexOf(".");
      if (dot > 0 && dot + 1 < seg.length) {
        const ext = seg.slice(dot + 1).toLowerCase();
        if (/^[a-z0-9]{1,8}$/.test(ext)) return ext;
      }
    } catch {}
    return "";
  }

  function inferFilename(urlStr, fallbackText) {
    try {
      const u = new URL(urlStr);
      const seg = decodeURIComponent((u.pathname.split("/").pop() || "").trim());
      if (seg) return seg;
    } catch {}
    const clean = String(fallbackText || "").trim();
    return clean || "download.bin";
  }

  function classifyLinkCategory(ext, hintKind) {
    if (hintKind === "video" || CATEGORY_EXTS.video.has(ext)) return "video";
    if (hintKind === "audio" || CATEGORY_EXTS.audio.has(ext)) return "audio";
    if (CATEGORY_EXTS.archive.has(ext)) return "archive";
    if (CATEGORY_EXTS.document.has(ext)) return "document";
    if (hintKind === "image" || CATEGORY_EXTS.image.has(ext)) return "image";
    if (CATEGORY_EXTS.program.has(ext)) return "program";
    return "other";
  }

  /**
   * Resolve, validate (http/https/ftp/ftps), classify, and deduplicate link entries collected from a page or selection.
   * Each input entry: `{ href, text?, kind? }`.
   */
  function extractLinksFromEntries(entries, baseUrl) {
    const seen = new Set();
    const out = [];
    for (const raw of entries || []) {
      const href = String(raw?.href || "").trim();
      if (!href || href.startsWith("javascript:") || href.startsWith("mailto:") || href.startsWith("#")) {
        continue;
      }
      let resolved;
      try {
        resolved = baseUrl ? new URL(href, baseUrl) : new URL(href);
      } catch {
        continue;
      }
      if (!["http:", "https:", "ftp:", "ftps:"].includes(resolved.protocol)) {
        continue;
      }
      const normalized = resolved.toString();
      if (seen.has(normalized)) continue;
      seen.add(normalized);
      const ext = inferExtension(normalized);
      const filename = inferFilename(normalized, raw?.text);
      const category = classifyLinkCategory(ext, raw?.kind);
      out.push({
        url: normalized,
        filename,
        text: String(raw?.text || "").trim(),
        ext,
        category,
      });
    }
    return out;
  }

  /**
   * Filter captured links by extension list, keyword substring, and category.
   */
  function filterCapturedLinks(links, { extensions = [], keyword = "", category = "all" } = {}) {
    const extSet = new Set(
      (extensions || [])
        .map((e) => String(e).trim().replace(/^\./, "").toLowerCase())
        .filter(Boolean)
    );
    const kw = String(keyword || "").trim().toLowerCase();
    const cat = String(category || "all").trim().toLowerCase();

    return (links || []).filter((item) => {
      if (cat && cat !== "all" && item.category !== cat) return false;
      if (extSet.size > 0 && !extSet.has(item.ext)) return false;
      if (kw) {
        const hay = `${item.filename} ${item.url} ${item.text}`.toLowerCase();
        if (!hay.includes(kw)) return false;
      }
      return true;
    });
  }

  const MODIFIER_KEY_NAMES = new Set([
    "alt", "option", "opt", "shift", "ctrl", "control", "meta", "cmd", "command", "win", "os", "altgraph",
  ]);

  function normalizeHotkeyKey(rawKey) {
    const k = String(rawKey || "").trim().toLowerCase();
    if (!k || MODIFIER_KEY_NAMES.has(k)) return null;
    if (k === "ins" || k === "insert") return "insert";
    if (k === "del" || k === "delete") return "delete";
    if (k === "esc" || k === "escape") return "escape";
    if (k === "space" || k === "spacebar" || rawKey === " ") return "space";
    return k;
  }

  /**
   * Parse a customizable hotkey combo string such as `"Alt+Shift"`, `"Option+Shift"`, `"Ctrl+Shift"`,
   * `"Alt"`, `"Insert"` / `"Ins"`, `"Delete"` / `"Del"`, or `"Alt+Insert"`.
   * Explicit `"none"` / `"off"` / `"disabled"` returns a disabled combo.
   */
  function parseHotkeyCombo(comboStr, defaultCombo = "Alt+Shift") {
    const raw = (comboStr === undefined || comboStr === null ? defaultCombo : String(comboStr)).trim();
    const lower = raw.toLowerCase();
    if (lower === "none" || lower === "off" || lower === "disabled") {
      return { alt: false, shift: false, ctrl: false, meta: false, key: null, disabled: true, specificity: 0 };
    }
    const effective = raw || String(defaultCombo || "Alt+Shift").trim();
    const parts = effective
      .split("+")
      .map((p) => p.trim().toLowerCase())
      .filter(Boolean);
    const parsed = { alt: false, shift: false, ctrl: false, meta: false, key: null, disabled: false, specificity: 0 };
    for (const p of parts) {
      if (p === "alt" || p === "option" || p === "opt") parsed.alt = true;
      else if (p === "shift") parsed.shift = true;
      else if (p === "ctrl" || p === "control") parsed.ctrl = true;
      else if (p === "meta" || p === "cmd" || p === "command" || p === "win") parsed.meta = true;
      else {
        const nk = normalizeHotkeyKey(p);
        if (nk) parsed.key = nk;
      }
    }
    parsed.specificity =
      (parsed.alt ? 1 : 0) +
      (parsed.shift ? 1 : 0) +
      (parsed.ctrl ? 1 : 0) +
      (parsed.meta ? 1 : 0) +
      (parsed.key ? 1 : 0);

    if (parsed.specificity === 0) {
      if (effective !== defaultCombo) {
        return parseHotkeyCombo(defaultCombo, "Alt+Shift");
      }
      parsed.alt = true;
      parsed.shift = true;
      parsed.specificity = 2;
    }
    return parsed;
  }

  function collectPressedKeys(modifiers) {
    const keys = new Set();
    const add = (k) => {
      const nk = normalizeHotkeyKey(k);
      if (nk) keys.add(nk);
    };
    if (modifiers?.key) add(modifiers.key);
    const pressed = modifiers?.pressedKeys;
    if (pressed && typeof pressed[Symbol.iterator] === "function") {
      for (const k of pressed) add(k);
    }
    return keys;
  }

  function matchesHotkeyCombo(m, combo) {
    if (!combo || combo.disabled || combo.specificity === 0) return false;
    if (
      m.alt !== combo.alt ||
      m.shift !== combo.shift ||
      m.ctrl !== combo.ctrl ||
      m.meta !== combo.meta
    ) {
      return false;
    }
    if (combo.key && !m.keys.has(combo.key)) return false;
    return true;
  }

  /**
   * Evaluate dual customizable hotkeys across Windows / macOS / Linux:
   * - Supports modifier combos (`Alt+Shift`, `Ctrl+Alt`, `Option+Shift`) and non-modifier keys (`Ins`/`Del`)
   * - More-specific combo cleanly wins over a subset combo (e.g. `Alt+Shift` over `Alt`, `Alt+Insert` over `Alt`)
   * - Returns `"force"`, `"suppress"`, or `"normal"`.
   */
  function evaluateModifierHotkeys(modifiers, forceComboStr = "Alt+Shift", bypassComboStr = "Alt") {
    const m = {
      alt: !!modifiers?.altKey,
      shift: !!modifiers?.shiftKey,
      ctrl: !!modifiers?.ctrlKey,
      meta: !!modifiers?.metaKey,
      keys: collectPressedKeys(modifiers),
    };
    const forceCombo = parseHotkeyCombo(forceComboStr, "Alt+Shift");
    const bypassCombo = parseHotkeyCombo(bypassComboStr, "Alt");
    const forceMatched = matchesHotkeyCombo(m, forceCombo);
    const bypassMatched = matchesHotkeyCombo(m, bypassCombo);

    if (forceMatched && bypassMatched) {
      return bypassCombo.specificity > forceCombo.specificity ? "suppress" : "force";
    }
    if (forceMatched) return "force";
    if (bypassMatched) return "suppress";
    return "normal";
  }

  /**
   * Build the canonical `batch_download_files` protocol message for adm-daemon.
   */
  function buildBatchSubmitMessage(selectedLinks, { queueId = "main", referer = null, cookies = null, userAgent = null } = {}) {
    const items = (selectedLinks || [])
      .filter((l) => l && typeof l.url === "string" && l.url.trim().length > 0)
      .map((l) => ({
        url: l.url.trim(),
        filename: l.filename || null,
        referer: l.referer || referer || null,
        cookies: l.cookies || cookies || null,
        user_agent: userAgent || null,
        headers: {},
      }));
    return {
      type: "batch_download_files",
      items,
      queue_id: queueId || "main",
      category: null,
    };
  }

  const api = {
    extractLinksFromEntries,
    filterCapturedLinks,
    normalizeHotkeyKey,
    parseHotkeyCombo,
    evaluateModifierHotkeys,
    buildBatchSubmitMessage,
  };

  root.AdmBulk = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
