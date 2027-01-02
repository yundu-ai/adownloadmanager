// Official yt-dlp transfer executor plugin.
// Decouples platform-specific URL matching from adm-daemon microkernel.

function matchesHost(host, domain) {
  return host === domain || host.endsWith("." + domain);
}

function parseUrlParts(raw) {
  const m = /^https?:\/\/([^/?#]+)([^?#]*)(?:\?([^#]*))?/i.exec(raw || "");
  if (!m) return null;
  const host = m[1].split(":")[0].toLowerCase();
  const path = m[2] || "/";
  const query = m[3] || "";
  return { host, path, query };
}

function hasQueryParam(query, key) {
  if (!query) return false;
  const pairs = query.split("&");
  for (let i = 0; i < pairs.length; i++) {
    const eq = pairs[i].indexOf("=");
    if (eq > 0 && pairs[i].slice(0, eq) === key && pairs[i].slice(eq + 1).length > 0) {
      return true;
    }
  }
  return false;
}

function isSupportedPlatformUrl(rawUrl, settings) {
  const parts = parseUrlParts(rawUrl);
  if (!parts) return false;
  const { host, path, query } = parts;

  const disabled = Array.isArray(settings && settings.disabled_domains)
    ? settings.disabled_domains
    : [];
  for (let i = 0; i < disabled.length; i++) {
    const d = String(disabled[i] || "").trim().toLowerCase();
    if (d && matchesHost(host, d)) return false;
  }

  const extra = Array.isArray(settings && settings.extra_domains)
    ? settings.extra_domains
    : [];
  for (let i = 0; i < extra.length; i++) {
    const d = String(extra[i] || "").trim().toLowerCase();
    if (d && matchesHost(host, d)) return true;
  }

  const trimmedPath = path.replace(/^\/+|\/+$/g, "");

  if (host === "youtu.be") return trimmedPath.length >= 6;
  if (matchesHost(host, "youtube.com")) {
    if (path === "/watch" && hasQueryParam(query, "v")) return true;
    return path.startsWith("/shorts/") || path.startsWith("/live/");
  }
  if (matchesHost(host, "tiktok.com")) {
    return path.indexOf("/video/") >= 0 || path.startsWith("/t/");
  }
  if (matchesHost(host, "douyin.com") || matchesHost(host, "iesdouyin.com")) {
    return (
      path.indexOf("/video/") >= 0 ||
      path.indexOf("/note/") >= 0 ||
      hasQueryParam(query, "modal_id")
    );
  }
  if (matchesHost(host, "bilibili.com")) {
    return path.startsWith("/video/") || path.startsWith("/bangumi/play/");
  }
  if (host === "b23.tv") return trimmedPath.length >= 4;
  if (matchesHost(host, "x.com") || matchesHost(host, "twitter.com")) {
    return path.indexOf("/status/") >= 0 || path.startsWith("/i/broadcasts/");
  }
  if (matchesHost(host, "instagram.com")) {
    return (
      path.startsWith("/reel/") ||
      path.startsWith("/reels/") ||
      path.startsWith("/p/") ||
      path.startsWith("/tv/") ||
      path.startsWith("/stories/")
    );
  }
  if (host === "fb.watch") return trimmedPath.length >= 4;
  if (matchesHost(host, "facebook.com")) {
    const hasV = hasQueryParam(query, "v");
    return (
      (path.startsWith("/watch") && (hasV || path.length > 7)) ||
      path.startsWith("/reel/") ||
      path.indexOf("/videos/") >= 0 ||
      path.startsWith("/share/v/") ||
      path.startsWith("/share/r/") ||
      (path === "/video.php" && hasV)
    );
  }
  if (matchesHost(host, "reddit.com")) return path.indexOf("/comments/") >= 0;
  if (matchesHost(host, "vimeo.com")) {
    const first = trimmedPath.split("/")[0] || "";
    return first.length > 0 && /^[0-9]+$/.test(first);
  }
  if (matchesHost(host, "twitch.tv")) {
    return (
      path.startsWith("/videos/") ||
      host === "clips.twitch.tv" ||
      path.indexOf("/clip/") >= 0
    );
  }
  return false;
}

function can_handle_transfer(req) {
  const settings = typeof adm !== "undefined" && adm.getSettings ? adm.getSettings() : {};
  const ok = isSupportedPlatformUrl(req && req.url, settings);
  if (!ok) {
    return { can_handle: false };
  }
  return {
    can_handle: true,
    mode: "ytdlp",
    reason: "Matched supported video platform page URL via official.ytdlp-executor",
  };
}
