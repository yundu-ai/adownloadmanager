// ADM JavaScript plugin template (runs in adm-daemon boa_engine sandbox).
// Zero sensitive permissions required for capture enrichment.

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

function truncateChars(text, maxLen) {
  var chars = Array.from(String(text || ""));
  if (chars.length <= maxLen) return text;
  return chars.slice(0, maxLen).join("").replace(/[.\s\-_]+$/u, "");
}

function on_capture_enrich(req) {
  var settings =
    typeof adm !== "undefined" && adm.getSettings ? adm.getSettings() : {};
  var template =
    typeof settings.filename_template === "string" &&
    settings.filename_template.trim()
      ? settings.filename_template.trim()
      : "{author} - {title}";
  var maxLen = Number(settings.max_filename_length);
  if (!Number.isFinite(maxLen) || maxLen < 24) maxLen = 120;
  if (maxLen > 200) maxLen = 200;

  var fields = req && req.fields ? req.fields : {};
  var author = sanitizeFilenameSegment(fields.author);
  var title = sanitizeFilenameSegment(fields.title);
  var videoId = sanitizeFilenameSegment(fields.video_id);

  var stem = "";
  if (author && title) {
    stem = sanitizeFilenameSegment(
      template
        .replace(/\{author\}/g, author)
        .replace(/\{title\}/g, title)
        .replace(/\{video_id\}/g, videoId)
    );
  } else if (title) {
    stem = title;
  } else if (author && videoId) {
    stem = sanitizeFilenameSegment(author + " - " + videoId);
  } else if (req && req.page_title) {
    stem = sanitizeFilenameSegment(req.page_title);
  }

  stem = truncateChars(stem, maxLen);
  if (!stem) {
    return null;
  }

  var metadata = {};
  if (author) metadata.author = author;
  if (videoId) metadata.video_id = videoId;

  var tags = [];
  if (author) tags.push(author);

  return {
    filename: stem + ".mp4",
    title: stem,
    tags: tags,
    metadata: metadata
  };
}
