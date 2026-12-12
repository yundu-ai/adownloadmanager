// Official ADM built-in Douyin plugin (`builtin.douyin`).
// Zero sensitive permissions; extracts active video author + description + video_id.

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
  cleaned = cleaned.replace(/^抖音\s*[-–—|·]?\s*记录美好生活$/u, "");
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
  } else {
    var fallbackTitle = sanitizeFilenameSegment(stripPlatformSuffix(req && req.page_title));
    if (fallbackTitle) {
      stem = fallbackTitle;
    }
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

  return {
    filename: stem + ".mp4",
    title: stem,
    tags: tags,
    metadata: metadata
  };
}
