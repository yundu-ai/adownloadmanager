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

  /**
   * Parse a customizable hotkey combo string such as `"Alt+Shift"`, `"Option+Shift"`, or `"Ctrl+Shift"`.
   */
  function parseHotkeyCombo(comboStr) {
    const raw = String(comboStr || "Alt+Shift").trim();
    const parts = raw
      .split("+")
      .map((p) => p.trim().toLowerCase())
      .filter(Boolean);
    const parsed = { alt: false, shift: false, ctrl: false, meta: false };
    for (const p of parts) {
      if (p === "alt" || p === "option" || p === "opt") parsed.alt = true;
      else if (p === "shift") parsed.shift = true;
      else if (p === "ctrl" || p === "control") parsed.ctrl = true;
      else if (p === "meta" || p === "cmd" || p === "command" || p === "win") parsed.meta = true;
    }
    if (!parsed.alt && !parsed.shift && !parsed.ctrl && !parsed.meta) {
      parsed.alt = true;
      parsed.shift = true;
    }
    return parsed;
  }

  /**
   * Evaluate modifier key state across Windows / macOS / Linux:
   * - Holding the configured force-capture combo (default `Alt+Shift` / `Option+Shift`) -> `"force"`
   * - Holding plain `Alt` / `Option` (without force combo) -> `"suppress"`
   * - Otherwise -> `"normal"`
   */
  function evaluateModifierHotkeys(modifiers, forceComboStr = "Alt+Shift") {
    const m = {
      alt: !!modifiers?.altKey,
      shift: !!modifiers?.shiftKey,
      ctrl: !!modifiers?.ctrlKey,
      meta: !!modifiers?.metaKey,
    };
    const combo = parseHotkeyCombo(forceComboStr);
    const forceMatched =
      (!combo.alt || m.alt) &&
      (!combo.shift || m.shift) &&
      (!combo.ctrl || m.ctrl) &&
      (!combo.meta || m.meta);
    if (forceMatched) return "force";
    if (m.alt && !m.ctrl && !m.meta) return "suppress";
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
    parseHotkeyCombo,
    evaluateModifierHotkeys,
    buildBatchSubmitMessage,
  };

  root.AdmBulk = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
