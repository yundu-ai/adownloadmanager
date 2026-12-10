// Interactive filter & checkbox picker page for bulk link downloads (Ticket 16).
const params = new URLSearchParams(location.search);
const sessionId = params.get("session") || "";

let allLinks = [];
let pageUrl = "";
const checkedUrls = new Set();

const kwInput = document.getElementById("keyword");
const extsInput = document.getElementById("exts");
const catSelect = document.getElementById("category");
const queueSelect = document.getElementById("queue-select");
const tbody = document.getElementById("rows");
const statusEl = document.getElementById("status");

function currentFiltered() {
  const extensions = extsInput.value
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  return AdmBulk.filterCapturedLinks(allLinks, {
    extensions,
    keyword: kwInput.value,
    category: catSelect.value,
  });
}

function render() {
  const list = currentFiltered();
  tbody.innerHTML = "";
  for (const item of list) {
    const tr = document.createElement("tr");
    const tdChk = document.createElement("td");
    const chk = document.createElement("input");
    chk.type = "checkbox";
    chk.checked = checkedUrls.has(item.url);
    chk.addEventListener("change", () => {
      if (chk.checked) checkedUrls.add(item.url);
      else checkedUrls.delete(item.url);
      updateSubmitLabel();
    });
    tdChk.appendChild(chk);

    const tdName = document.createElement("td");
    tdName.textContent = item.filename;
    const tdExt = document.createElement("td");
    tdExt.textContent = item.ext || "—";
    const tdCat = document.createElement("td");
    tdCat.textContent = item.category;
    const tdUrl = document.createElement("td");
    tdUrl.className = "url";
    tdUrl.title = item.url;
    tdUrl.textContent = item.url;

    tr.append(tdChk, tdName, tdExt, tdCat, tdUrl);
    tbody.appendChild(tr);
  }
  updateSubmitLabel();
}

function updateSubmitLabel() {
  const visible = currentFiltered();
  const count = visible.filter((i) => checkedUrls.has(i.url)).length;
  document.getElementById("submit-btn").textContent = `Download Selected (${count})`;
}

async function init() {
  const data = await chrome.runtime.sendMessage({ kind: "get_bulk_session", sessionId });
  if (!data || !data.ok) {
    statusEl.textContent = "Session expired or empty.";
    return;
  }
  allLinks = data.links || [];
  pageUrl = data.pageUrl || "";
  document.getElementById("heading").textContent =
    `ADM Batch Link Capture — ${data.pageTitle || pageUrl} (${allLinks.length})`;
  for (const l of allLinks) checkedUrls.add(l.url);

  const queues = data.queues || [{ queue_id: "main", name: "Main Queue" }];
  queueSelect.innerHTML = "";
  for (const q of queues) {
    const opt = document.createElement("option");
    opt.value = q.queue_id;
    opt.textContent = q.name || q.queue_id;
    queueSelect.appendChild(opt);
  }
  render();
}

kwInput.addEventListener("input", render);
extsInput.addEventListener("input", render);
catSelect.addEventListener("change", render);

document.getElementById("select-all").addEventListener("click", () => {
  for (const item of currentFiltered()) checkedUrls.add(item.url);
  render();
});

document.getElementById("select-none").addEventListener("click", () => {
  for (const item of currentFiltered()) checkedUrls.delete(item.url);
  render();
});

document.getElementById("submit-btn").addEventListener("click", async () => {
  const selected = currentFiltered().filter((item) => checkedUrls.has(item.url));
  if (selected.length === 0) return;
  const resp = await chrome.runtime.sendMessage({
    kind: "submit_bulk_links",
    links: selected,
    queueId: queueSelect.value || "main",
    pageUrl,
  });
  if (resp?.ok) {
    statusEl.textContent = `Queued ${resp.acceptedCount} downloads in ADM.`;
    setTimeout(() => window.close(), 900);
  } else {
    statusEl.textContent = `Error: ${resp?.error || "failed to submit"}`;
  }
});

init();
