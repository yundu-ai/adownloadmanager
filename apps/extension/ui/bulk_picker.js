// Interactive filter, wildcard matcher, HEAD size probe & checkbox picker page for bulk link downloads.
const params = new URLSearchParams(location.search)
const sessionId = params.get("session") || ""

let allLinks = []
let pageUrl = ""
const checkedUrls = new Set()
const probedSizes = new Map() // url -> number | null
const probingUrls = new Set()
let isProbing = false

const patternInput = document.getElementById("pattern")
const kwInput = document.getElementById("keyword")
const extsInput = document.getElementById("exts")
const catSelect = document.getElementById("category")
const hideWebPagesChk = document.getElementById("hide-web-pages")
const queueSelect = document.getElementById("queue-select")
const probeBtn = document.getElementById("probe-sizes-btn")
const summaryEl = document.getElementById("selected-summary")
const probeProgressEl = document.getElementById("probe-progress")
const tbody = document.getElementById("rows")
const statusEl = document.getElementById("status")

function currentFiltered() {
  const extensions = extsInput.value
    .split(/[\s,]+/)
    .map((s) => s.trim())
    .filter(Boolean)
  return AdmBulkCapture.filterLinks(allLinks, {
    extensions,
    keyword: kwInput.value,
    pattern: patternInput.value,
    category: catSelect.value,
    hideWebPages: !!hideWebPagesChk.checked,
  })
}

function renderSizeCellText(url) {
  if (probingUrls.has(url)) return "..."
  if (!probedSizes.has(url)) return "—"
  return AdmBulkCapture.formatFileSize(probedSizes.get(url))
}

function render() {
  const list = currentFiltered()
  const frag = document.createDocumentFragment()
  const tdBase = "px-2 py-1.5 border-b border-ext-surface text-left"
  for (const item of list) {
    const tr = document.createElement("tr")
    const tdChk = document.createElement("td")
    tdChk.className = tdBase
    const chk = document.createElement("input")
    chk.type = "checkbox"
    chk.checked = checkedUrls.has(item.url)
    chk.addEventListener("change", () => {
      if (chk.checked) checkedUrls.add(item.url)
      else checkedUrls.delete(item.url)
      updateSubmitLabel()
    })
    tdChk.appendChild(chk)

    const tdName = document.createElement("td")
    tdName.className = tdBase
    tdName.textContent = item.filename
    const tdExt = document.createElement("td")
    tdExt.className = tdBase
    tdExt.textContent = item.ext || "—"
    const tdCat = document.createElement("td")
    tdCat.className = tdBase
    tdCat.textContent = item.category
    const tdSize = document.createElement("td")
    tdSize.className = probingUrls.has(item.url)
      ? "size pending px-2 py-1.5 border-b border-ext-surface text-left whitespace-nowrap tabular-nums text-slate-500"
      : "size px-2 py-1.5 border-b border-ext-surface text-left whitespace-nowrap tabular-nums text-slate-300"
    tdSize.textContent = renderSizeCellText(item.url)
    const tdUrl = document.createElement("td")
    tdUrl.className =
      "url px-2 py-1.5 border-b border-ext-surface text-left max-w-[440px] overflow-hidden text-ellipsis whitespace-nowrap text-ext-muted"
    tdUrl.title = item.url
    tdUrl.textContent = item.url

    tr.append(tdChk, tdName, tdExt, tdCat, tdSize, tdUrl)
    frag.appendChild(tr)
  }
  tbody.replaceChildren(frag)
  updateSubmitLabel(list)
}

function updateSubmitLabel(visibleList = null) {
  const visible = visibleList || currentFiltered()
  const selected = visible.filter((i) => checkedUrls.has(i.url))
  let totalBytes = 0
  let knownCount = 0
  for (const item of selected) {
    const sz = probedSizes.get(item.url)
    if (typeof sz === "number" && sz >= 0) {
      totalBytes += sz
      knownCount += 1
    }
  }
  const sizePart =
    knownCount > 0 ? ` · ${AdmBulkCapture.formatFileSize(totalBytes)}${knownCount < selected.length ? "+" : ""}` : ""
  document.getElementById("submit-btn").textContent = `Download Selected (${selected.length}${sizePart})`
  summaryEl.textContent =
    knownCount > 0
      ? `Showing ${visible.length} of ${allLinks.length} · Selected: ${selected.length} (${AdmBulkCapture.formatFileSize(totalBytes)} known across ${knownCount}/${selected.length})`
      : `Showing ${visible.length} of ${allLinks.length} · Selected: ${selected.length}`
}

async function probeUrlsInChunks(urls) {
  const targets = Array.from(new Set(urls.filter((u) => /^https?:\/\//i.test(u) && !probedSizes.has(u))))
  if (targets.length === 0 || isProbing) return
  isProbing = true
  probeBtn.disabled = true

  const CHUNK_SIZE = 12
  let done = 0
  for (const u of targets) probingUrls.add(u)
  probeProgressEl.textContent = `Checking sizes (0/${targets.length})...`
  render()

  try {
    for (let i = 0; i < targets.length; i += CHUNK_SIZE) {
      const chunk = targets.slice(i, i + CHUNK_SIZE)
      const resp = await chrome.runtime.sendMessage({
        kind: "probe_bulk_sizes",
        urls: chunk,
        concurrency: 6,
      })
      const sizes = resp?.ok && resp.sizes ? resp.sizes : {}
      for (const u of chunk) {
        probingUrls.delete(u)
        const val = sizes[u]
        probedSizes.set(u, typeof val === "number" && val >= 0 ? val : null)
      }
      done += chunk.length
      probeProgressEl.textContent =
        done < targets.length ? `Checking sizes (${done}/${targets.length})...` : `Checked ${targets.length} link(s).`
      render()
    }
  } catch (err) {
    for (const u of targets) probingUrls.delete(u)
    probeProgressEl.textContent = `Size check failed: ${String(err)}`
    render()
  } finally {
    isProbing = false
    probeBtn.disabled = false
  }
}

async function init() {
  const data = await chrome.runtime.sendMessage({ kind: "get_bulk_session", sessionId })
  if (!data || !data.ok) {
    statusEl.textContent = "Session expired or empty."
    return
  }
  allLinks = data.links || []
  pageUrl = data.pageUrl || ""
  document.getElementById("heading").textContent =
    `ADM Batch Link Capture — ${data.pageTitle || pageUrl} (${allLinks.length})`
  for (const l of allLinks) checkedUrls.add(l.url)

  const queues = data.queues || [{ queue_id: "main", name: "Main Queue" }]
  queueSelect.innerHTML = ""
  for (const q of queues) {
    const opt = document.createElement("option")
    opt.value = q.queue_id
    opt.textContent = q.name || q.queue_id
    queueSelect.appendChild(opt)
  }
  render()

  // Auto-probe small visible sets (e.g. from selection bubble) without flooding huge pages.
  const initialVisible = currentFiltered().map((item) => item.url)
  if (initialVisible.length > 0 && initialVisible.length <= 20) {
    probeUrlsInChunks(initialVisible)
  }
}

let filterRenderTimer = null
function scheduleRender() {
  if (filterRenderTimer) clearTimeout(filterRenderTimer)
  filterRenderTimer = setTimeout(() => {
    filterRenderTimer = null
    render()
  }, 80)
}

patternInput.addEventListener("input", scheduleRender)
kwInput.addEventListener("input", scheduleRender)
extsInput.addEventListener("input", scheduleRender)
catSelect.addEventListener("change", render)
hideWebPagesChk.addEventListener("change", render)

probeBtn.addEventListener("click", () => {
  const visible = currentFiltered()
  const checkedVisible = visible.filter((i) => checkedUrls.has(i.url)).map((i) => i.url)
  const targets = checkedVisible.length > 0 ? checkedVisible : visible.map((i) => i.url)
  // Allow re-probing items whose previous size was unknown if everything was already probed
  const unprobed = targets.filter((u) => !probedSizes.has(u))
  if (unprobed.length === 0) {
    for (const u of targets) {
      if (probedSizes.get(u) == null) probedSizes.delete(u)
    }
  }
  probeUrlsInChunks(targets)
})

document.getElementById("select-all").addEventListener("click", () => {
  for (const item of currentFiltered()) checkedUrls.add(item.url)
  render()
})

document.getElementById("select-none").addEventListener("click", () => {
  for (const item of currentFiltered()) checkedUrls.delete(item.url)
  render()
})

document.getElementById("submit-btn").addEventListener("click", async () => {
  const selected = currentFiltered().filter((item) => checkedUrls.has(item.url))
  if (selected.length === 0) return
  const resp = await chrome.runtime.sendMessage({
    kind: "submit_bulk_links",
    links: selected,
    queueId: queueSelect.value || "main",
    pageUrl,
  })
  if (resp?.ok) {
    statusEl.textContent = `Queued ${resp.acceptedCount} downloads in ADM.`
    setTimeout(() => window.close(), 900)
  } else {
    statusEl.textContent = `Error: ${resp?.error || "failed to submit"}`
  }
})

init()
