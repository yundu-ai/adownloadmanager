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

  const WEB_PAGE_EXTENSIONS = new Set([
    "html", "htm", "xhtml", "shtml", "php", "asp", "aspx", "jsp", "jspx", "cfm", "cgi", "do", "action",
  ]);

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

  function isWebPageLink(item) {
    if (!item) return false;
    const ext = String(item.ext ?? inferExtension(item.url || "")).trim().toLowerCase();
    if (WEB_PAGE_EXTENSIONS.has(ext)) return true;
    if (!ext) {
      const cat = String(item.category || "").toLowerCase();
      if (cat === "video" || cat === "audio" || cat === "image") return false;
      try {
        const proto = new URL(item.url || "").protocol;
        if (proto === "http:" || proto === "https:") return true;
      } catch {}
    }
    return false;
  }

  function wildcardToRegExp(pattern) {
    const escaped = String(pattern || "").replace(/[.+^${}()|[\]\\]/g, "\\$&");
    return new RegExp("^" + escaped.replace(/\*/g, ".*").replace(/\?/g, ".") + "$", "i");
  }

  function matchesWildcardPattern(item, rawPattern) {
    const pat = String(rawPattern || "").trim();
    if (!pat) return true;
    const filename = String(item?.filename || "");
    const url = String(item?.url || "");
    if (pat.includes("*") || pat.includes("?")) {
      const re = wildcardToRegExp(pat);
      return re.test(filename) || re.test(url);
    }
    const lower = pat.toLowerCase();
    return filename.toLowerCase().includes(lower) || url.toLowerCase().includes(lower);
  }

  /**
   * Filter captured links by extension list, keyword substring, wildcard pattern,
   * category, and optional hideWebPages toggle.
   */
  function filterCapturedLinks(
    links,
    { extensions = [], keyword = "", pattern = "", wildcard = "", category = "all", hideWebPages = false } = {}
  ) {
    const extSet = new Set(
      (extensions || [])
        .map((e) => String(e).trim().replace(/^\./, "").toLowerCase())
        .filter(Boolean)
    );
    const kw = String(keyword || "").trim().toLowerCase();
    const effectivePattern = String(pattern || wildcard || "").trim();
    const cat = String(category || "all").trim().toLowerCase();

    return (links || []).filter((item) => {
      if (hideWebPages && isWebPageLink(item)) return false;
      if (cat && cat !== "all" && item.category !== cat) return false;
      if (extSet.size > 0 && !extSet.has(item.ext)) return false;
      if (effectivePattern && !matchesWildcardPattern(item, effectivePattern)) return false;
      if (kw) {
        const hay = `${item.filename} ${item.url} ${item.text}`.toLowerCase();
        if (!hay.includes(kw)) return false;
      }
      return true;
    });
  }

  function parseRemoteSizeFromHeaders(headers) {
    if (!headers) return null;
    let contentRange = null;
    let contentLength = null;

    if (typeof headers.get === "function") {
      contentRange = headers.get("content-range");
      contentLength = headers.get("content-length");
    } else if (Array.isArray(headers)) {
      for (const h of headers) {
        const name = String(h?.name || "").toLowerCase();
        if (name === "content-range") contentRange = h.value;
        else if (name === "content-length") contentLength = h.value;
      }
    } else if (typeof headers === "object") {
      for (const [k, v] of Object.entries(headers)) {
        const name = k.toLowerCase();
        if (name === "content-range") contentRange = v;
        else if (name === "content-length") contentLength = v;
      }
    }

    if (contentRange != null) {
      const m = String(contentRange).match(/\/\s*(\d+)\s*$/);
      if (m) {
        const total = Number(m[1]);
        if (Number.isFinite(total) && total >= 0) return total;
      }
    }
    if (contentLength != null) {
      const trimmed = String(contentLength).trim();
      if (/^\d+$/.test(trimmed)) {
        const len = Number(trimmed);
        if (Number.isFinite(len) && len >= 0) return len;
      }
    }
    return null;
  }

  function formatFileSize(bytes) {
    if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) return "—";
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${Math.round(bytes)} B`;
  }

  async function probeUrlsWithConcurrency(urls, probeFn, concurrency = 6, onProgress = null) {
    const unique = Array.from(new Set((urls || []).filter((u) => typeof u === "string" && u.trim())));
    const results = {};
    if (unique.length === 0 || typeof probeFn !== "function") return results;

    const limit = Math.max(1, Math.min(Number(concurrency) || 6, unique.length));
    let cursor = 0;

    async function worker() {
      while (cursor < unique.length) {
        const idx = cursor++;
        const url = unique[idx];
        let size = null;
        try {
          const val = await probeFn(url);
          size = typeof val === "number" && Number.isFinite(val) && val >= 0 ? val : null;
        } catch {
          size = null;
        }
        results[url] = size;
        if (typeof onProgress === "function") {
          try {
            onProgress(url, size);
          } catch {}
        }
      }
    }

    await Promise.all(Array.from({ length: limit }, () => worker()));
    return results;
  }

  async function probeSingleUrlSize(url, { fetchImpl = null, timeoutMs = 6000 } = {}) {
    if (!url || !/^https?:\/\//i.test(url)) return null;
    const doFetch = fetchImpl || (typeof fetch === "function" ? fetch : null);
    if (!doFetch) return null;
    const ctrl = typeof AbortController === "function" ? new AbortController() : null;
    const timer = ctrl ? setTimeout(() => ctrl.abort(), timeoutMs) : null;
    try {
      const resp = await doFetch(url, {
        method: "HEAD",
        redirect: "follow",
        credentials: "include",
        signal: ctrl?.signal,
      });
      if (resp.ok) {
        const size = parseRemoteSizeFromHeaders(resp.headers);
        if (size != null) return size;
      }
      if (resp.status === 405 || resp.status === 501) {
        const rangeResp = await doFetch(url, {
          method: "GET",
          headers: { Range: "bytes=0-0" },
          redirect: "follow",
          credentials: "include",
          signal: ctrl?.signal,
        });
        const size = parseRemoteSizeFromHeaders(rangeResp.headers);
        try { await rangeResp.body?.cancel?.(); } catch {}
        return size;
      }
      return null;
    } catch {
      return null;
    } finally {
      if (timer) clearTimeout(timer);
    }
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
    WEB_PAGE_EXTENSIONS,
    extractLinksFromEntries,
    isWebPageLink,
    matchesWildcardPattern,
    filterCapturedLinks,
    filterLinks: filterCapturedLinks,
    parseRemoteSizeFromHeaders,
    formatFileSize,
    probeUrlsWithConcurrency,
    probeSingleUrlSize,
    normalizeHotkeyKey,
    parseHotkeyCombo,
    evaluateModifierHotkeys,
    buildBatchSubmitMessage,
  };

  root.AdmBulk = api;
  root.AdmBulkCapture = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
