;(() => {
  function create(origin, config) {
    const path = new RegExp(config.path)
    function localVideo(src) {
      try {
        const url = new URL(src)
        return url.origin === origin &&
          (url.protocol === "blob:" ? config.blob === true : url.protocol === "https:" && path.test(url.pathname))
      } catch {
        return false
      }
    }

    // A service worker may time out on slow ranges. Retry before committing any bytes.
    async function fetchPart(src, offset, signal) {
      const blob = src.startsWith("blob:")
      for (let attempt = 0; ; attempt++) {
        signal?.throwIfAborted()
        try {
          const end = offset + 1048575
          const response = await fetch(src, {
            headers: blob ? {} : { Range: `bytes=${offset}-${end}` },
            redirect: "error",
            signal,
          })
          if (response.status !== 206) return { response }
          return { response, chunk: await response.arrayBuffer() }
        } catch (error) {
          if (signal?.aborted || blob || attempt >= 2 || error.name !== "TypeError") throw error
        }
      }
    }

    async function copyVideo(src, write, signal) {
      if (!localVideo(src)) throw new Error("Unsupported source")
      let offset = 0
      let total
      do {
        const { response, chunk } = await fetchPart(src, offset, signal)
        if (!response.ok) throw new Error(`HTTP ${response.status}`)
        const type = response.headers.get("Content-Type") || ""
        if (!/^(video\/|application\/octet-stream)/i.test(type)) throw new Error("Invalid video type")
        if (response.status === 200 && offset === 0 && response.body) {
          const length = Number(response.headers.get("Content-Length"))
          const reader = response.body.getReader()
          for (;;) {
            const { done, value } = await reader.read()
            if (done) break
            offset += value.byteLength
            await write(value, offset, length)
          }
          if (!offset || (length && length !== offset)) throw new Error("Incomplete video")
          return
        }
        const range = response.headers.get("Content-Range")?.match(/^bytes (\d+)-(\d+)\/(\d+)$/i)
        if (response.status !== 206 || !range) throw new Error("Missing range")
        const [start, end, size] = range.slice(1).map(Number)
        if (!Number.isSafeInteger(size) || start !== offset || end < start || end >= size || (total && total !== size)) {
          throw new Error("Inconsistent range")
        }
        total = size
        if (chunk.byteLength !== end - start + 1) throw new Error("Incomplete range")
        offset = end + 1
        await write(chunk, offset, total)
      } while (offset < total)
    }

    function playable(video) {
      // controlsList describes native player controls, not whether a readable media resource exists.
      return video.isConnected && !video.mediaKeys && localVideo(video.currentSrc)
    }

    function needsPicker(done, total, pickerAvailable) {
      return pickerAvailable && (!total || Math.max(done, total) > 64 * 1024 * 1024)
    }

    if (typeof window === "undefined") return { localVideo, copyVideo, playable, needsPicker }
    const lifetime = new AbortController()
    const options = { capture: true, signal: lifetime.signal }

    const button = document.createElement("button")
    button.type = "button"
    button.style.cssText = "position:fixed;right:20px;bottom:86px;z-index:2147483647;padding:9px 14px;border-radius:16px;background:#1677bd;color:white;cursor:pointer"
    const zh = navigator.language.startsWith("zh")
    const idle = zh ? "ADM 保存视频" : "ADM Save video"
    let active
    let job
    let pickOnRetry = false
    let activeSrc
    function bindPlayer({ target }) {
      if (job || !(target instanceof HTMLVideoElement) || target.paused) return
      if (target.clientWidth < 120 || target.clientHeight < 60) return
      const viewer = target.closest(config.viewer)
      if (!viewer && active?.isConnected && active.closest(config.viewer)) return
      const parent = viewer || document.body
      if (active === target && activeSrc === target.currentSrc && button.parentNode === parent) return
      if (!playable(target)) {
        if (viewer || active === target) button.remove()
        return
      }
      const rect = target.getBoundingClientRect()
      if (rect.bottom <= 0 || rect.top >= innerHeight || rect.left >= innerWidth || rect.right <= 0) return
      pickOnRetry = false
      active = target
      activeSrc = target.currentSrc
      button.textContent = idle
      parent.append(button)
    }
    // A playing preview can move into a modal without another playing event.
    document.addEventListener("playing", bindPlayer, options)
    document.addEventListener("timeupdate", bindPlayer, options)

    // Some viewers close on outside clicks. Keep this interaction inside the player.
    for (const type of ["pointerdown", "pointerup", "mousedown", "mouseup", "click"]) {
      window.addEventListener(type, (event) => {
        if (event.target !== button || !event.isTrusted) return
        event.stopImmediatePropagation()
        if (type === "click") save(event)
      }, options)
    }

    async function save(event) {
      event.preventDefault()
      if (job) return job.abort()
      if (!active || active.currentSrc !== activeSrc || !playable(active)) return button.remove()
      const rect = active.getBoundingClientRect()
      if (!rect.width || !rect.height || rect.bottom <= 0 || rect.top >= innerHeight) return button.remove()
      const src = active.currentSrc
      const name = `${config.filename}-${Date.now()}.mp4`
      job = new AbortController()
      const cancel = zh ? "取消" : "Cancel"
      let stage = zh ? "选择文件" : "Choose file"
      button.textContent = stage
      let file
      try {
        if (pickOnRetry && window.showSaveFilePicker) {
          const handle = await window.showSaveFilePicker({ suggestedName: name })
          job.signal.throwIfAborted()
          stage = zh ? "打开文件" : "Opening file"
          button.textContent = stage
          file = await handle.createWritable()
        }
        stage = zh ? "读取视频" : "Reading video"
        button.textContent = zh ? "等候首段 · 取消" : "Waiting for video · Cancel"
        const parts = []
        await copyVideo(src, async (chunk, done, total) => {
          stage = zh ? "写入文件" : "Writing file"
          job.signal.throwIfAborted()
          if (file) await file.write(chunk)
          else {
            if (needsPicker(done, total, !!window.showSaveFilePicker)) {
              pickOnRetry = true
              throw new Error("Choose destination")
            }
            if (Math.max(total || 0, done) > 512 * 1024 * 1024) throw new Error("Too large")
            parts.push(chunk)
          }
          const percent = total ? ` · ${Math.floor(done * 100 / total)}%` : ""
          button.textContent = `${cancel} · ${(done / 1048576).toFixed(1)} MB${percent}`
          stage = zh ? "读取视频" : "Reading video"
        }, job.signal)
        job.signal.throwIfAborted()
        stage = zh ? "保存文件" : "Saving file"
        if (file) await file.close()
        else {
          const link = document.createElement("a")
          link.href = URL.createObjectURL(new Blob(parts, { type: "video/mp4" }))
          link.download = name
          link.click()
          setTimeout(() => URL.revokeObjectURL(link.href), 60000)
        }
        button.textContent = file
          ? (zh ? "已保存 · 再次保存" : "Saved · Save again")
          : (zh ? "已交给浏览器 · 再次保存" : "Download started · Save again")
      } catch (error) {
        const cancelled = job.signal.aborted || (pickOnRetry && !file && error.name === "AbortError")
        job.abort()
        await file?.abort().catch(() => {})
        if (error.message === "Choose destination" || (cancelled && pickOnRetry)) {
          button.textContent = zh ? "ADM 选择保存位置" : "ADM Choose save location"
          return
        }
        button.textContent = cancelled ? idle :
          error.message === "Too large" ? (zh ? "请使用支持流式保存的浏览器" : "Streaming save required") :
            `${stage} · ${/^HTTP \d{3}$/.test(error.message) ? error.message : error.name} · ${zh ? "重试" : "Retry"}`
      } finally {
        job = null
      }
    }
    for (const target of document.querySelectorAll("video")) bindPlayer({ target })
    return () => {
      lifetime.abort()
      job?.abort()
      button.remove()
    }
  }

  if (typeof window === "undefined") {
    module.exports = { create }
    return
  }
  let dispose
  let current
  globalThis.AdmLocalVideo = {
    sync(config) {
      const key = JSON.stringify(config)
      if (current === key) return
      dispose?.()
      dispose = undefined
      current = undefined
      if (!config || location.protocol !== "https:") return
      try {
        document.createDocumentFragment().querySelector(config.viewer)
        dispose = create(location.origin, config)
        current = key
      } catch {}
    },
  }
})()
