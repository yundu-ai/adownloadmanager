const msg = (key, fallback) => chrome.i18n?.getMessage(key) || fallback;

document.getElementById("title").textContent = msg("popup_title", "ADM");
document.getElementById("reconnect").textContent = msg("btn_reconnect", "Reconnect");
document.getElementById("sec-media").textContent = msg("sec_media", "Detected Media");
document.getElementById("sec-tasks").textContent = msg("sec_tasks", "Active Tasks");

async function refresh() {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  const state = await chrome.runtime.sendMessage({ kind: "popup_state", tabId: tab?.id ?? -1 });

  const badge = document.getElementById("status");
  badge.textContent = msg(`status_${state.mode}`, state.mode);
  badge.className = `badge ${state.mode}`;

  const mediaEl = document.getElementById("media");
  mediaEl.innerHTML = "";
  if (!state.media.length) {
    mediaEl.innerHTML = `<div class="empty">${msg("empty_media", "No media detected.")}</div>`;
  } else {
    for (const m of state.media) {
      const div = document.createElement("div");
      div.className = "item";
      const titleText = m.pageTitle || tab?.title || "";
      div.innerHTML = `<div><strong>[${m.mediaKind.toUpperCase()}]</strong> <span class="title"></span></div><div class="url"></div>`;
      div.querySelector(".title").textContent = titleText;
      div.querySelector(".url").textContent = m.mediaUrl;
      const btn = document.createElement("button");
      btn.textContent = msg("btn_download_remux", "Download & Remux");
      btn.onclick = () => {
        chrome.runtime.sendMessage({
          kind: "popup_download_media",
          mediaUrl: m.mediaUrl,
          pageUrl: m.pageUrl || tab?.url || null,
          pageTitle: titleText || null,
        });
      };
      div.appendChild(btn);
      mediaEl.appendChild(div);
    }
  }

  const tasksEl = document.getElementById("tasks");
  tasksEl.innerHTML = "";
  if (!state.tasks.length) {
    tasksEl.innerHTML = `<div class="empty">${msg("empty_tasks", "No downloads yet.")}</div>`;
  } else {
    for (const t of state.tasks) {
      const pct = t.total_bytes
        ? `${((t.downloaded_bytes * 100) / t.total_bytes).toFixed(1)}%`
        : `${t.downloaded_bytes} B`;
      const div = document.createElement("div");
      div.className = "item";
      div.textContent = `${t.filename} — ${t.status} (${pct}, ${Math.round(t.speed_bps / 1024)} KB/s)`;
      tasksEl.appendChild(div);
    }
  }
}

document.getElementById("reconnect").onclick = async () => {
  await chrome.runtime.sendMessage({ kind: "popup_reconnect" });
  setTimeout(refresh, 400);
};

refresh();
setInterval(refresh, 1000);
