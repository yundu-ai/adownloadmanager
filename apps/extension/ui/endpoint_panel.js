// Popup UI controller for switching between Auto (Native Host) and Custom multi-ADM WebSocket instances.
class AdmEndpointPanel {
  constructor({ container, msg, onChanged, onFeedback }) {
    this.container = container
    this.msg = msg || ((_, fb) => fb)
    this.onChanged = onChanged
    this.onFeedback = onFeedback
    this.formOpen = false
    this.editingId = null
    this.lastSnapshot = null
    this.lastError = null
    this.lastRenderedSig = ""
  }

  update(endpoints, connectionError) {
    if (!this.container || !endpoints) return
    this.lastSnapshot = endpoints
    this.lastError = connectionError || null
    const sig = JSON.stringify({
      mode: endpoints.mode,
      activeId: endpoints.activeId,
      profiles: endpoints.profiles,
      err: this.lastError,
      formOpen: this.formOpen,
      editingId: this.editingId,
    })
    if (sig === this.lastRenderedSig) return
    if (this.formOpen && this.container.querySelector("form")) {
      const errEl = this.container.querySelector("[data-endpoint-error]")
      if (errEl) {
        errEl.textContent = this.lastError || ""
        errEl.hidden = !this.lastError
      }
      return
    }
    const activeSelect = this.container.querySelector("select")
    if (activeSelect && document.activeElement === activeSelect) return
    this.lastRenderedSig = sig
    this.render()
  }

  openForm(profile = null) {
    this.formOpen = true
    this.editingId = profile?.id || null
    this.lastRenderedSig = ""
    this.render(profile)
  }

  closeForm() {
    this.formOpen = false
    this.editingId = null
    this.lastRenderedSig = ""
    this.render()
  }

  render(editProfile = null) {
    const snap = this.lastSnapshot || { mode: "auto", activeId: null, profiles: [] }
    const activeCustom =
      snap.mode === "custom" ? snap.profiles.find((p) => p.id === snap.activeId) || null : null

    this.container.replaceChildren()
    const card = document.createElement("div")
    card.className = "bg-ext-surface border-ext-border mb-2 rounded-lg border px-2.5 py-2"

    const header = document.createElement("div")
    header.className = "mb-1.5 flex items-center justify-between gap-2"
    const label = document.createElement("span")
    label.className = "text-[11px] font-semibold text-slate-200"
    label.textContent = this.msg("label_adm_endpoint", "连接目标 (ADM 实例)")
    header.appendChild(label)

    const actions = document.createElement("div")
    actions.className = "flex items-center gap-1"

    const addBtn = document.createElement("button")
    addBtn.type = "button"
    addBtn.className =
      "bg-ext-border hover:bg-slate-600 cursor-pointer rounded border-0 px-2 py-0.5 text-[11px] text-white"
    addBtn.textContent = this.formOpen ? this.msg("btn_cancel", "取消") : this.msg("btn_add_endpoint", "+ 添加")
    addBtn.onclick = () => (this.formOpen ? this.closeForm() : this.openForm(null))
    actions.appendChild(addBtn)

    if (activeCustom && !this.formOpen) {
      const editBtn = document.createElement("button")
      editBtn.type = "button"
      editBtn.className =
        "bg-ext-border hover:bg-slate-600 cursor-pointer rounded border-0 px-2 py-0.5 text-[11px] text-white"
      editBtn.textContent = this.msg("btn_edit", "编辑")
      editBtn.onclick = () => this.openForm(activeCustom)
      actions.appendChild(editBtn)

      const delBtn = document.createElement("button")
      delBtn.type = "button"
      delBtn.className =
        "bg-red-600 hover:bg-red-700 cursor-pointer rounded border-0 px-2 py-0.5 text-[11px] text-white"
      delBtn.textContent = this.msg("btn_delete", "删除")
      delBtn.onclick = async () => {
        const resp = await chrome.runtime.sendMessage({ kind: "popup_delete_endpoint", id: activeCustom.id })
        if (resp?.ok) {
          this.onFeedback?.("已删除自定义 ADM 实例并切回自动模式", false)
          this.onChanged?.()
        }
      }
      actions.appendChild(delBtn)
    }

    header.appendChild(actions)
    card.appendChild(header)

    const select = document.createElement("select")
    select.className = "bg-ext-bg border-ext-border w-full rounded border px-2 py-1 text-xs text-slate-50"
    const autoOpt = document.createElement("option")
    autoOpt.value = "auto"
    autoOpt.textContent = this.msg("endpoint_mode_auto", "自动模式（Native Host 自动发现）")
    select.appendChild(autoOpt)

    for (const p of snap.profiles) {
      const opt = document.createElement("option")
      opt.value = `custom:${p.id}`
      opt.textContent = `${p.name} · ${p.wsUrl.replace(/^wss?:\/\//, "")}`
      select.appendChild(opt)
    }
    select.value = activeCustom ? `custom:${activeCustom.id}` : "auto"
    select.onchange = async () => {
      const val = select.value
      const payload = val.startsWith("custom:")
        ? { kind: "popup_select_endpoint", mode: "custom", activeId: val.slice(7) }
        : { kind: "popup_select_endpoint", mode: "auto", activeId: null }
      const resp = await chrome.runtime.sendMessage(payload)
      if (resp?.ok) {
        this.onFeedback?.(val === "auto" ? "已切换到自动模式" : "已切换 ADM 实例，正在重连…", false)
        this.onChanged?.()
      }
    }
    card.appendChild(select)

    const errBox = document.createElement("div")
    errBox.dataset.endpointError = "1"
    errBox.className = "mt-2 text-[11px] leading-snug text-red-300"
    errBox.textContent = this.lastError || ""
    errBox.hidden = !this.lastError
    card.appendChild(errBox)

    if (this.formOpen) {
      card.appendChild(this.buildForm(editProfile || activeCustom))
    }

    this.container.appendChild(card)
  }

  buildForm(existing) {
    const isEdit = Boolean(this.editingId && existing)
    const form = document.createElement("form")
    form.className = "border-ext-border mt-2 flex flex-col gap-1.5 border-t pt-2"

    const inputCls =
      "bg-ext-bg border-ext-border w-full box-border rounded border px-2 py-1 text-[11px] text-slate-50"

    const pasteInput = document.createElement("input")
    pasteInput.type = "text"
    pasteInput.className = inputCls
    pasteInput.placeholder = "快捷粘贴 ADM 凭据（ws://.../?token=... 或 JSON）"

    const nameInput = document.createElement("input")
    nameInput.type = "text"
    nameInput.className = inputCls
    nameInput.placeholder = "实例名称（可选，如：便携版 ADM）"
    nameInput.value = isEdit ? existing.name : ""

    const urlInput = document.createElement("input")
    urlInput.type = "text"
    urlInput.className = inputCls
    urlInput.placeholder = "WebSocket 地址（如 ws://127.0.0.1:17890）"
    urlInput.value = isEdit ? existing.wsUrl : "ws://127.0.0.1:17890"

    const tokenInput = document.createElement("input")
    tokenInput.type = "password"
    tokenInput.className = inputCls
    tokenInput.placeholder = isEdit ? "Bearer Token（留空保持原 Token 不变）" : "Bearer Token（在 ADM 设置→诊断复制）"

    const applyPasted = () => {
      const parsed = globalThis.AdmEndpoints?.parseEndpointCredential(pasteInput.value)
      if (!parsed) return
      urlInput.value = parsed.wsUrl
      tokenInput.value = parsed.authToken
      if (parsed.name && !nameInput.value.trim()) nameInput.value = parsed.name
      pasteInput.value = ""
      this.onFeedback?.("已自动解析连接地址与 Token", false)
    }
    pasteInput.addEventListener("input", applyPasted)
    pasteInput.addEventListener("paste", () => setTimeout(applyPasted, 0))

    const submitRow = document.createElement("div")
    submitRow.className = "mt-2 flex items-center justify-between gap-1.5"
    const tip = document.createElement("span")
    tip.className = "text-[11px] text-slate-300"
    tip.textContent = "直连 WebSocket，不依赖 Native Host"
    const saveBtn = document.createElement("button")
    saveBtn.type = "submit"
    saveBtn.className =
      "bg-ext-primary hover:bg-ext-primary-hover cursor-pointer rounded border-0 px-2.5 py-1 text-[11px] font-medium text-white"
    saveBtn.textContent = isEdit ? "保存并重连" : "添加并连接"
    submitRow.append(tip, saveBtn)

    form.append(pasteInput, nameInput, urlInput, tokenInput, submitRow)
    form.onsubmit = async (ev) => {
      ev.preventDefault()
      const resp = await chrome.runtime.sendMessage({
        kind: "popup_save_endpoint",
        profile: {
          id: isEdit ? existing.id : undefined,
          name: nameInput.value,
          wsUrl: urlInput.value,
          authToken: tokenInput.value,
        },
      })
      if (resp?.ok) {
        this.closeForm()
        this.onFeedback?.("已保存 ADM 实例并尝试连接", false)
        this.onChanged?.()
      } else {
        this.onFeedback?.(resp?.error || "保存失败，请检查地址与 Token", true)
      }
    }
    return form
  }
}

if (typeof globalThis !== "undefined") globalThis.AdmEndpointPanel = AdmEndpointPanel
