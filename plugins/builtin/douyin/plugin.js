// Official ADM built-in Douyin plugin (`builtin.douyin`).
// Zero sensitive permissions; derives filenames from active video author + caption + video_id
// (never falls back to HTML <head><title>) and preserves the video's native container extension.

var MIME_TO_EXT = {
  "video/mp4": "mp4",
  "video/x-m4v": "m4v",
  "video/webm": "webm",
  "video/x-matroska": "mkv",
  "video/x-flv": "flv",
  "video/quicktime": "mov",
  "video/mp2t": "ts",
  "video/x-msvideo": "avi",
  "video/avi": "avi",
  "video/ogg": "ogv",
  "video/3gpp": "3gp",
  "audio/mp4": "m4a",
  "audio/x-m4a": "m4a",
  "audio/mpeg": "mp3",
  "audio/mp3": "mp3",
  "audio/webm": "webm",
  "audio/ogg": "ogg",
  "audio/opus": "opus",
  "audio/aac": "aac",
  "audio/flac": "flac",
  "audio/wav": "wav"
};

var DIRECT_MEDIA_EXTS = {
  mp4: "mp4",
  m4v: "m4v",
  m4s: "mp4",
  webm: "webm",
  mkv: "mkv",
  flv: "flv",
  mov: "mov",
  ts: "ts",
  m2ts: "ts",
  avi: "avi",
  ogv: "ogv",
  "3gp": "3gp",
  m4a: "m4a",
  mp3: "mp3",
  aac: "aac",
  ogg: "ogg",
  opus: "opus",
  flac: "flac",
  wav: "wav"
};

function collapseWhitespace(text) {
  return String(text || "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function sanitizeFilenameSegment(text) {
  return collapseWhitespace(text)
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "");
}

function stripPlatformSuffix(text) {
  var cleaned = collapseWhitespace(text);
  cleaned = cleaned.replace(/\s*[-–—|·]\s*抖音.*$/u, "");
  cleaned = cleaned.replace(/^抖音\s*[-–—|·]?\s*记录美好生活.*$/u, "");
  cleaned = cleaned.replace(/^抖音$/u, "");
  return cleaned.trim();
}

function cleanAuthor(raw, stripAtPrefix) {
  var text = collapseWhitespace(raw);
  if (!text) return "";
  if (stripAtPrefix) {
    text = text.replace(/^[@＠]+/u, "").trim();
  }
  return sanitizeFilenameSegment(text);
}

function cleanDescription(raw, stripHashtags) {
  var text = collapseWhitespace(raw);
  if (!text) return "";
  if (stripHashtags) {
    text = text.replace(/#[^\s#]+/gu, " ");
  }
  text = text.replace(/(?:\.\.\.|…)?\s*(?:展开|收起)\s*$/u, "");
  text = stripPlatformSuffix(text);
  return sanitizeFilenameSegment(text);
}

function extractVideoIdFromUrl(pageUrl) {
  var url = String(pageUrl || "");
  var modalMatch = url.match(/[?&]modal_id=(\d+)/);
  if (modalMatch && modalMatch[1]) return modalMatch[1];
  var pathMatch = url.match(/\/(?:video|note)\/(\d+)/);
  if (pathMatch && pathMatch[1]) return pathMatch[1];
  return "";
}

function truncateChars(text, maxLen) {
  var arr = Array.from(String(text || ""));
  if (arr.length <= maxLen) return text;
  return arr.slice(0, maxLen).join("").replace(/[.\s\-_]+$/u, "");
}

function detectExtensionFromMedia(mediaList) {
  if (!Array.isArray(mediaList) || mediaList.length === 0) return "";
  var primary = mediaList[0];
  for (var i = 0; i < mediaList.length; i++) {
    var item = mediaList[i];
    if (!item || item.drm_protected) continue;
    var mime = String(item.mime || "").toLowerCase();
    var kind = String(item.kind || "").toLowerCase();
    if (mime.indexOf("video/") === 0 || (kind && kind !== "m4a" && kind !== "mp3" && kind !== "aac")) {
      primary = item;
      break;
    }
  }
  if (!primary) return "";

  var mimeBase = String(primary.mime || "").split(";")[0].trim().toLowerCase();
  if (mimeBase && MIME_TO_EXT[mimeBase]) return MIME_TO_EXT[mimeBase];

  var urlStr = String(primary.url || "");
  var mimeParam = urlStr.match(/[?&]mime_type=([^&]+)/i);
  if (mimeParam && mimeParam[1]) {
    var decodedMime = "";
    try { decodedMime = decodeURIComponent(mimeParam[1]).replace(/_/g, "/").toLowerCase(); } catch (e) {}
    if (decodedMime && MIME_TO_EXT[decodedMime]) return MIME_TO_EXT[decodedMime];
  }

  var pathOnly = urlStr.split("?")[0].split("#")[0];
  var extMatch = pathOnly.match(/\.([a-z0-9]{2,5})$/i);
  if (extMatch && extMatch[1]) {
    var rawExt = extMatch[1].toLowerCase();
    if (DIRECT_MEDIA_EXTS[rawExt]) return DIRECT_MEDIA_EXTS[rawExt];
  }

  var kindLower = String(primary.kind || "").trim().toLowerCase();
  if (kindLower && DIRECT_MEDIA_EXTS[kindLower]) return DIRECT_MEDIA_EXTS[kindLower];

  return "";
}

function on_capture_enrich(req) {
  var settings = (typeof adm !== "undefined" && adm.getSettings) ? adm.getSettings() : {};
  var template = typeof settings.filename_template === "string" && settings.filename_template.trim()
    ? settings.filename_template.trim()
    : "{author} - {description}";
  var stripHashtags = Boolean(settings.strip_hashtags);
  var stripAtPrefix = settings.strip_at_prefix !== false;
  var appendVideoId = Boolean(settings.append_video_id);
  var maxLen = Number(settings.max_filename_length);
  if (!Number.isFinite(maxLen) || maxLen < 24) maxLen = 120;
  if (maxLen > 200) maxLen = 200;

  var fields = (req && req.fields) ? req.fields : {};
  var author = cleanAuthor(fields.author, stripAtPrefix);
  var description = cleanDescription(fields.description, stripHashtags);
  var videoId = sanitizeFilenameSegment(fields.video_id || extractVideoIdFromUrl(req && req.page_url));

  // Douyin naming relies strictly on video author + description (+ video_id fallback),
  // never falling back to generic HTML <head><title>.
  var stem = "";
  if (author && description) {
    stem = template
      .replace(/\{author\}/g, author)
      .replace(/\{description\}/g, description)
      .replace(/\{video_id\}/g, videoId);
    stem = sanitizeFilenameSegment(stem);
  } else if (author && videoId) {
    stem = sanitizeFilenameSegment(author + " - " + videoId);
  } else if (description) {
    stem = description;
  } else if (author) {
    stem = author;
  } else if (videoId) {
    stem = "douyin_" + videoId;
  }

  if (!stem) {
    return null;
  }

  var shouldAppendId = appendVideoId && videoId && template.indexOf("{video_id}") === -1 && stem.indexOf(videoId) === -1;
  if (shouldAppendId) {
    var suffix = " [" + videoId + "]";
    var suffixLen = Array.from(suffix).length;
    var bodyBudget = Math.max(8, maxLen - suffixLen);
    stem = sanitizeFilenameSegment(truncateChars(stem, bodyBudget) + suffix);
  } else {
    stem = truncateChars(stem, maxLen);
  }
  if (!stem) {
    return null;
  }

  var metadata = { platform: "douyin" };
  if (author) metadata.author = author;
  if (videoId) metadata.video_id = videoId;

  var tags = ["douyin"];
  if (author) tags.push(author);

  var preferredMediaUrls = [];
  var videoUri = collapseWhitespace(fields.video_uri);
  if (videoUri && Array.isArray(req && req.media)) {
    for (var j = 0; j < req.media.length; j++) {
      var mUrl = String(req.media[j] && req.media[j].url || "");
      if (mUrl && mUrl.indexOf(videoUri) !== -1) {
        preferredMediaUrls.push(mUrl);
      }
    }
  }

  var detectedExt = detectExtensionFromMedia(req && req.media);
  var out = {
    filename: detectedExt ? (stem + "." + detectedExt) : stem,
    title: stem,
    tags: tags,
    metadata: metadata
  };
  if (preferredMediaUrls.length > 0) {
    out.preferred_media_urls = preferredMediaUrls;
  }
  return out;
}
