// Isolated Shadow DOM floating video download bar anchored to <video> top-right corner (ADR-0002).
(() => {
  if (window.__adm_shadow_panel_init__) return;
  window.__adm_shadow_panel_init__ = true;

  class AdmVideoFloatingBar {
    constructor() {
      this.mediaItems = new Map(); // mediaUrl -> entry
      this.probeCache = new Map(); // mediaUrl -> MediaProbeResultDto
      this.hostEl = null;
      this.shadow = null;
      this.barBtn = null;
      this.menuEl = null;
      this.activeVideo = null;
      this.menuOpen = false;
      this.autoBestQuality = false;

      this.mount();
      this.bindTracking();
    }

    mount() {
      const host = document.createElement("adm-download-panel");
      host.style.cssText =
        "position:fixed;z-index:2147483647;display:none;pointer-events:auto;font-family:system-ui,sans-serif;";
      const shadow = host.attachShadow({ mode: "open" });
      shadow.innerHTML = `
        <style>
          .adm-wrap { position: relative; display: inline-flex; flex-direction: column; align-items: flex-end; }
          .adm-btn {
            background: linear-gradient(135deg, #2563eb, #1d4ed8);
            color: #fff; border: 1px solid rgba(255,255,255,0.22); border-radius: 6px;
            padding: 5px 10px; font-size: 12px; font-weight: 600; cursor: pointer;
            box-shadow: 0 3px 10px rgba(0,0,0,0.35); display: flex; align-items: center; gap: 6px;
          }
          .adm-btn:hover { background: #1d4ed8; }
          .adm-btn.drm { background: #475569; color: #cbd5e1; cursor: not-allowed; }
          .adm-menu {
            margin-top: 4px; min-width: 240px; max-width: 340px; max-height: 280px; overflow-y: auto;
            background: #0f172a; color: #f8fafc; border: 1px solid #334155; border-radius: 8px;
            box-shadow: 0 8px 24px rgba(0,0,0,0.45); padding: 6px; display: none;
          }
          .adm-menu.open { display: block; }
          .adm-item {
            width: 100%; text-align: left; background: transparent; color: #e2e8f0; border: 0;
            border-radius: 5px; padding: 6px 8px; font-size: 12px; cursor: pointer; display: block;
          }
          .adm-item:hover { background: #1e293b; color: #38bdf8; }
          .adm-drm { color: #fca5a5; font-size: 12px; padding: 6px 8px; }
          .adm-status { color: #94a3b8; font-size: 11px; padding: 4px 8px; }
        </style>
        <div class="adm-wrap">
          <button class="adm-btn" type="button">⬇ Download Video</button>
          <div class="adm-menu"></div>
        </div>
      `;
      this.hostEl = host;
      this.shadow = shadow;
      this.barBtn = shadow.querySelector(".adm-btn");
      this.menuEl = shadow.querySelector(".adm-menu");

      this.barBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        this.onButtonClick();
      });
      document.addEventListener("click", () => this.closeMenu());

      const attach = () => {
        if (!this.hostEl.isConnected && document.documentElement) {
          document.documentElement.appendChild(this.hostEl);
        }
      };
      if (document.documentElement) attach();
      else document.addEventListener("DOMContentLoaded", attach, { once: true });
    }

    addMedia(entry) {
      if (!entry || !entry.mediaUrl) return;
      this.mediaItems.set(entry.mediaUrl, entry);
      this.refreshPosition();
    }

    setAutoBestQuality(val) {
      this.autoBestQuality = !!val;
    }

    closeMenu() {
      this.menuOpen = false;
      this.menuEl?.classList.remove("open");
    }

    findTargetVideo() {
      if (document.fullscreenElement) return null;
      const videos = Array.from(document.querySelectorAll("video"));
      let best = null;
      let bestArea = 0;
      for (const v of videos) {
        const rect = v.getBoundingClientRect();
        if (rect.width < 160 || rect.height < 90) continue;
        if (rect.bottom < 0 || rect.top > window.innerHeight) continue;
        const area = rect.width * rect.height;
        if (area > bestArea) {
          bestArea = area;
          best = v;
        }
      }
      return best;
    }

    refreshPosition() {
      if (!this.hostEl) return;
      const video = this.findTargetVideo();
      this.activeVideo = video;
      if (!video || this.mediaItems.size === 0) {
        this.hostEl.style.display = "none";
        this.closeMenu();
        return;
      }
      const rect = video.getBoundingClientRect();
      this.hostEl.style.display = "block";
      this.hostEl.style.top = `${Math.max(8, rect.top + 8)}px`;
      this.hostEl.style.right = `${Math.max(8, window.innerWidth - rect.right + 8)}px`;

      const allDrm = Array.from(this.mediaItems.values()).every((m) => m.isDrmHint);
      this.barBtn.classList.toggle("drm", allDrm);
      this.barBtn.textContent = allDrm
        ? "🔒 DRM Protected"
        : `⬇ ADM (${this.mediaItems.size})`;
    }

    async onButtonClick() {
      if (this.menuOpen) {
        this.closeMenu();
        return;
      }
      const entries = Array.from(this.mediaItems.values());
      if (entries.length === 0) return;

      // Prefer manifest streams (HLS / DASH) over raw video segments when multiple items exist.
      const manifestEntries = entries.filter(
        (m) => m.mediaKind === "hls" || m.mediaKind === "dash"
      );
      const primary =
        manifestEntries.length > 0
          ? manifestEntries[manifestEntries.length - 1]
          : entries[entries.length - 1];
      if (this.autoBestQuality && !primary.isDrmHint) {
        this.startDownload(primary.mediaUrl, primary.pageTitle, null);
        return;
      }

      this.menuOpen = true;
      this.menuEl.classList.add("open");
      this.menuEl.innerHTML = `<div class="adm-status">Probing Media Variants...</div>`;

      let probeResult = this.probeCache.get(primary.mediaUrl) || null;
      if (!probeResult && (primary.mediaKind === "hls" || primary.mediaKind === "dash")) {
        try {
          const resp = await chrome.runtime.sendMessage({
            kind: "probe_media_for_panel",
            mediaUrl: primary.mediaUrl,
            pageUrl: primary.pageUrl || location.href,
            pageTitle: primary.pageTitle || document.title,
          });
          if (resp?.ok && resp.result) {
            probeResult = resp.result;
            this.probeCache.set(primary.mediaUrl, probeResult);
          }
        } catch {}
      }

      const model = globalThis.AdmRules
        ? globalThis.AdmRules.buildVariantMenuModel(probeResult, primary)
        : { drmProtected: false, items: [{ label: primary.mediaUrl, manifestUrl: primary.mediaUrl, selection: null }] };

      this.menuEl.innerHTML = "";
      if (model.drmProtected) {
        this.barBtn.classList.add("drm");
        const drmDiv = document.createElement("div");
        drmDiv.className = "adm-drm";
        drmDiv.textContent = model.drmMessage;
        this.menuEl.appendChild(drmDiv);
        return;
      }

      let chosenAudioId = model.audioTracks?.[0]?.id || null;
      let chosenSubId = null;

      if (model.audioTracks?.length > 1) {
        const audioSel = document.createElement("select");
        audioSel.style.cssText =
          "width:100%;margin-bottom:4px;background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:4px;padding:3px;font-size:11px;";
        for (const a of model.audioTracks) {
          const opt = document.createElement("option");
          opt.value = a.id;
          opt.textContent = `Audio: ${a.label}`;
          audioSel.appendChild(opt);
        }
        audioSel.addEventListener("click", (e) => e.stopPropagation());
        audioSel.addEventListener("change", () => { chosenAudioId = audioSel.value || null; });
        this.menuEl.appendChild(audioSel);
      }

      if (model.subtitleTracks?.length > 0) {
        const subSel = document.createElement("select");
        subSel.style.cssText =
          "width:100%;margin-bottom:6px;background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:4px;padding:3px;font-size:11px;";
        const noneOpt = document.createElement("option");
        noneOpt.value = "";
        noneOpt.textContent = "Subtitle: None";
        subSel.appendChild(noneOpt);
        for (const st of model.subtitleTracks) {
          const opt = document.createElement("option");
          opt.value = st.id;
          opt.textContent = `Subtitle: ${st.label}`;
          subSel.appendChild(opt);
        }
        subSel.addEventListener("click", (e) => e.stopPropagation());
        subSel.addEventListener("change", () => { chosenSubId = subSel.value || null; });
        this.menuEl.appendChild(subSel);
      }

      for (const item of model.items) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "adm-item";
        btn.textContent = item.label;
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          const sel = item.selection
            ? {
                ...item.selection,
                audio_id: item.selection.audio_only ? item.selection.audio_id : chosenAudioId,
                subtitle_id: item.selection.audio_only ? null : chosenSubId,
              }
            : null;
          this.startDownload(item.manifestUrl, model.suggestedTitle, sel);
          this.closeMenu();
        });
        this.menuEl.appendChild(btn);
      }
    }

    startDownload(mediaUrl, title, selection) {
      chrome.runtime
        .sendMessage({
          kind: "popup_download_media",
          mediaUrl,
          pageUrl: location.href,
          pageTitle: title || document.title,
          selection: selection || null,
        })
        .catch(() => {});
    }

    bindTracking() {
      const update = () => this.refreshPosition();
      window.addEventListener("scroll", update, { passive: true, capture: true });
      window.addEventListener("resize", update, { passive: true });
      document.addEventListener("fullscreenchange", update);
      const mo = new MutationObserver(() => this.refreshPosition());
      const startObserve = () => {
        if (document.body) {
          mo.observe(document.body, { childList: true, subtree: true });
        }
      };
      if (document.body) startObserve();
      else document.addEventListener("DOMContentLoaded", startObserve, { once: true });
    }
  }

  window.__adm_floating_bar__ = new AdmVideoFloatingBar();
})();
