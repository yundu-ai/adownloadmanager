// Official multi-platform subtitle provider routing plugin.
// Decouples bilibili-cli / yt-dlp subtitle routing from adm-daemon.

function on_subtitle_fetch(req) {
  const url = String((req && req.page_url) || "").toLowerCase();
  if (!url) return null;
  if (url.indexOf("bilibili.com") >= 0 || url.indexOf("b23.tv") >= 0 || url.startsWith("bv")) {
    return {
      tracks: [],
      provider_name: "bilibili_cli",
    };
  }
  return {
    tracks: [],
    provider_name: "yt_dlp",
  };
}
