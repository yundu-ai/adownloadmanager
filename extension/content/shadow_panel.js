// Isolated Shadow DOM floating media download bar anchored to visible <video> or <audio> players (ADR-0002).
(() => {
  if (window.__adm_shadow_panel_init__) return;
  window.__adm_shadow_panel_init__ = true;

  const t = (key, fallback) => {
    try {
      return chrome?.i18n?.getMessage?.(key) || fallback;
    } catch {
      return fallback;
    }
  };

  class AdmMediaFloatingBar {
    constructor() {
      this.mediaItems = new Map(); // mediaUrl -> entry
      this.probeCache = new Map(); // mediaUrl -> MediaProbeResultDto
      this.subtitleState = { tracks: [], translationLanguages: [], timedtextContext: null };
      this.subtitlePreferences = null;
      this.subRenderer = globalThis.AdmSubtitlePanelRenderer
        ? new globalThis.AdmSubtitlePanelRenderer({
            onStateChange: () => { if (this.menuOpen) this.renderMenu(); },
            onAfterAction: () => this.closeMenu(),
          })
        : null;
      this.mediaPanelSettings = globalThis.AdmMediaFilter
        ? globalThis.AdmMediaFilter.normalizeMediaPanelSettings(null)
        : { excluded_domains: [], capture_audio_players: true };
      this.hostEl = null;
      this.shadow = null;
      this.barBtn = null;
      this.hideBtn = null;
      this.menuEl = null;
      this.toastEl = null;
      this.activeMediaEl = null;
      this.selectedMediaUrl = null;
      this.menuOpen = false;
      this.hiddenForSession = false;
      this.autoBestQuality = false;
      this.toastTimer = null;

      this.mount();
      this.bindTracking();
    }

    mount() {
      const host = document.createElement("adm-download-panel");
      host.style.cssText =
        "position:fixed;z-index:2147483647;display:none;pointer-events:auto;font-family:system-ui,sans-serif;";
      const shadow = host.attachShadow({ mode: "open" });
      const css = globalThis.AdmPanelModel?.SHADOW_PANEL_STYLES || "";
      shadow.innerHTML = `
        <style>${css}</style>
        <div class="adm-wrap">
          <div class="adm-bar">
            <button class="adm-btn" type="button">⬇ ADM</button>
            <button class="adm-hide-btn" type="button" title="">×</button>
          </div>
          <div class="adm-toast"></div>
          <div class="adm-menu"></div>
        </div>
      `;
      this.hostEl = host;
      this.shadow = shadow;
      this.barBtn = shadow.querySelector(".adm-btn");
      this.hideBtn = shadow.querySelector(".adm-hide-btn");
      this.toastEl = shadow.querySelector(".adm-toast");
      this.menuEl = shadow.querySelector(".adm-menu");
      this.hideBtn.title = t("panel_hide_once", "Hide once");

      this.barBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        this.onButtonClick();
      });
      this.hideBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        this.hideForSession();
      });
      this.menuEl.addEventListener("click", (e) => e.stopPropagation());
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
      const prev = this.mediaItems.get(entry.mediaUrl);
      const isDrm = Boolean(prev?.isDrmHint || prev?.drmProtected || entry.isDrmHint || entry.drmProtected || entry.drm_protected);
      const merged = prev
        ? {
            ...prev, ...entry,
            pageTitle: entry.pageTitle || prev.pageTitle, pageUrl: entry.pageUrl || prev.pageUrl,
            label: entry.label || prev.label, isDrmHint: isDrm, drmProtected: isDrm,
            isLive: Boolean(prev.isLive || entry.isLive),
            sizeBytes: entry.sizeBytes != null ? entry.sizeBytes : prev.sizeBytes,
            enrichedFilename: entry.enrichedFilename || prev.enrichedFilename || null,
            enrichedTitle: entry.enrichedTitle || prev.enrichedTitle || null,
            enrichedTags: entry.enrichedTags?.length ? entry.enrichedTags : prev.enrichedTags || [],
            enrichedMetadata: { ...(prev.enrichedMetadata || {}), ...(entry.enrichedMetadata || {}) },
          }
        : { ...entry, isDrmHint: isDrm, drmProtected: isDrm };
      this.mediaItems.set(entry.mediaUrl, merged);
      globalThis.AdmStreamPairing?.pairTabMediaEntries(this.mediaItems.values());
      this.refreshPosition();
      if (this.menuOpen) this.renderMenu();
    }

    applyEnrichment(payload) {
      if (!payload) return;
      if (Array.isArray(payload.entries) && payload.entries.length > 0) {
        const nextMap = new Map();
        for (const item of payload.entries) {
          if (!item?.mediaUrl) continue;
          const prev = this.mediaItems.get(item.mediaUrl);
          const isDrm = Boolean(prev?.isDrmHint || prev?.drmProtected || item.isDrmHint || item.drmProtected || item.drm_protected);
          nextMap.set(item.mediaUrl, { ...(prev || {}), ...item, isDrmHint: isDrm, drmProtected: isDrm });
        }
        if (nextMap.size > 0) {
          this.mediaItems = nextMap;
          globalThis.AdmStreamPairing?.pairTabMediaEntries(this.mediaItems.values());
        }
      }
      if (Array.isArray(payload.extraSubtitles) && payload.extraSubtitles.length > 0 && globalThis.AdmSubtitles) {
        this.subtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(this.subtitleState.tracks, payload.extraSubtitles, {});
      }
      this.refreshPosition();
      if (this.menuOpen) this.renderMenu();
    }

    setAutoBestQuality(val) { this.autoBestQuality = !!val; }

    setSubtitles(state) {
      if (!state) return;
      this.subtitleState = {
        tracks: Array.isArray(state.tracks) ? state.tracks : [],
        translationLanguages: Array.isArray(state.translationLanguages) ? state.translationLanguages : [],
        timedtextContext: state.timedtextContext || null,
        pageUrl: state.pageUrl || location.href, pageTitle: state.pageTitle || document.title,
      };
      this.refreshPosition();
      if (this.menuOpen) this.renderMenu();
    }

    setSubtitlePreferences(prefs) { this.subtitlePreferences = prefs || null; this.subRenderer?.applyPreferences(prefs); }

    setMediaPanelSettings(settings) {
      if (globalThis.AdmMediaFilter) this.mediaPanelSettings = globalThis.AdmMediaFilter.normalizeMediaPanelSettings(settings);
      else if (settings && typeof settings === "object") this.mediaPanelSettings = settings;
      this.refreshPosition();
    }

    hideForSession() { this.hiddenForSession = true; this.closeMenu(); if (this.hostEl) this.hostEl.style.display = "none"; }

    excludeCurrentSitePermanently() {
      const host = globalThis.AdmPanelModel?.extractHostForExclusion(location.href) || location.hostname;
      this.hideForSession();
      if (host) {
        const list = Array.isArray(this.mediaPanelSettings?.excluded_domains) ? [...this.mediaPanelSettings.excluded_domains] : [];
        if (!list.some((d) => String(d).toLowerCase() === host.toLowerCase())) {
          list.push(host);
          this.mediaPanelSettings = { ...this.mediaPanelSettings, excluded_domains: list };
        }
        chrome.runtime.sendMessage({ kind: "exclude_media_panel_domain", domain: host }).catch(() => {});
      }
    }

    showToast(text, isError = false) {
      if (!this.toastEl) return;
      this.toastEl.textContent = text;
      this.toastEl.classList.toggle("error", !!isError);
      this.toastEl.classList.add("show");
      if (this.toastTimer) clearTimeout(this.toastTimer);
      this.toastTimer = setTimeout(() => { this.toastEl?.classList.remove("show"); }, 3500);
    }

    closeMenu() { this.menuOpen = false; this.menuEl?.classList.remove("open"); }

    findTargetMediaElement(mediaPanelSettings = this.mediaPanelSettings) {
      const elements = Array.from(document.querySelectorAll("video, audio"));
      if (globalThis.AdmPanelModel) {
        return globalThis.AdmPanelModel.pickTargetMediaElement(elements, { width: window.innerWidth, height: window.innerHeight }, mediaPanelSettings, document.fullscreenElement);
      }
      if (document.fullscreenElement) return null;
      return elements.find((el) => { const r = el.getBoundingClientRect(); return el.tagName === "VIDEO" && r.width >= 160 && r.height >= 90; }) || null;
    }

    refreshPosition() {
      if (!this.hostEl) return;
      const target = this.findTargetMediaElement(this.mediaPanelSettings);
      this.activeMediaEl = target;
      const subCount = (this.subtitleState.tracks || []).length;
      const visible = globalThis.AdmPanelModel
        ? globalThis.AdmPanelModel.shouldShowPanel({
            pageUrl: location.href,
            mediaPanelSettings: this.mediaPanelSettings,
            hiddenForSession: this.hiddenForSession,
            hasTargetElement: Boolean(target),
            mediaCount: this.mediaItems.size + subCount,
          })
        : !this.hiddenForSession && Boolean(target) && (this.mediaItems.size > 0 || subCount > 0);

      if (!visible) {
        this.hostEl.style.display = "none";
        this.closeMenu();
        return;
      }

      const rect = target.getBoundingClientRect();
      this.hostEl.style.display = "block";
      this.hostEl.style.top = `${Math.max(8, rect.top + 8)}px`;
      this.hostEl.style.right = `${Math.max(8, window.innerWidth - rect.right + 8)}px`;

      const values = Array.from(this.mediaItems.values());
      const ui = globalThis.AdmPanelModel?.computeFloatingButtonAppearance(values, this.subtitleState, t)
        || { allDrm: false, anyLive: false, text: `⬇ ADM (${values.length})` };
      this.barBtn.classList.toggle("drm", ui.allDrm);
      this.barBtn.classList.toggle("live", !ui.allDrm && ui.anyLive);
      this.barBtn.textContent = ui.text;
    }

    resolveSelectedEntry() {
      const selectorItems = globalThis.AdmPanelModel
        ? globalThis.AdmPanelModel.buildStreamSelectorItems(this.mediaItems.values())
        : Array.from(this.mediaItems.values()).map((entry) => ({
            mediaUrl: entry.mediaUrl,
            mediaKind: entry.mediaKind,
            shortLabel: String(entry.mediaKind || "MEDIA").toUpperCase(),
            isLive: !!entry.isLive,
            entry,
          }));
      if (selectorItems.length === 0) return { selectorItems: [], selected: null };
      let current = selectorItems.find((s) => s.mediaUrl === this.selectedMediaUrl);
      if (!current) {
        current = selectorItems[0];
        this.selectedMediaUrl = current.mediaUrl;
      }
      return { selectorItems, selected: current.entry };
    }

    async onButtonClick() {
      if (this.menuOpen) {
        this.closeMenu();
        return;
      }
      const { selected } = this.resolveSelectedEntry();
      const hasSubs = (this.subtitleState.tracks || []).length > 0;
      if (!selected && !hasSubs) return;
      if (selected && this.autoBestQuality && !selected.isDrmHint && this.mediaItems.size === 1 && !hasSubs) {
        this.startDownload(selected, null, selected.pageTitle, !!selected.isLive);
        return;
      }
      this.menuOpen = true;
      this.menuEl.classList.add("open");
      await this.renderMenu();
    }

    appendSubtitleSection(hasVideo) {
      this.subRenderer?.renderInto(this.menuEl, {
        subtitleState: this.subtitleState,
        subtitlePreferences: this.subtitlePreferences,
        hasVideo,
        pageUrl: location.href,
        pageTitle: this.subtitleState.pageTitle || document.title,
      });
    }

    async renderMenu() {
      const { selectorItems, selected } = this.resolveSelectedEntry();
      if (!selected) {
        this.menuEl.innerHTML = "";
        this.appendSubtitleSection(false);
        this.appendMenuFooter();
        return;
      }
      const isManifest = globalThis.AdmMediaFilter
        ? globalThis.AdmMediaFilter.isManifestKind(selected.mediaKind)
        : selected.mediaKind === "hls" || selected.mediaKind === "dash";

      this.menuEl.innerHTML = "";
      this.appendStreamTabs(selectorItems, selected.mediaUrl);

      const bodyWrap = document.createElement("div");
      this.menuEl.appendChild(bodyWrap);

      let probeResult = this.probeCache.get(selected.mediaUrl) || null;
      if (!probeResult && isManifest) {
        bodyWrap.innerHTML = `<div class="adm-status">${t("panel_probing", "Probing media variants...")}</div>`;
        this.appendMenuFooter();
        try {
          const resp = await chrome.runtime.sendMessage({
            kind: "probe_media_for_panel",
            mediaUrl: selected.mediaUrl,
            pageUrl: selected.pageUrl || location.href,
            pageTitle: selected.pageTitle || document.title,
          });
          if (resp?.ok && resp.result) {
            probeResult = resp.result;
            this.probeCache.set(selected.mediaUrl, probeResult);
            if (probeResult.is_live) {
              selected.isLive = true;
              this.refreshPosition();
            }
            if (globalThis.AdmSubtitles) {
              const mSubs = globalThis.AdmSubtitles.mapManifestProbeSubtitles(probeResult);
              if (mSubs.length > 0) {
                this.subtitleState.tracks = globalThis.AdmSubtitles.mergeAndDeduplicateSubtitles(
                  this.subtitleState.tracks,
                  mSubs,
                  {}
                );
              }
            }
          }
        } catch {}
        if (!this.menuOpen || this.selectedMediaUrl !== selected.mediaUrl) return;
        this.menuEl.innerHTML = "";
        this.appendStreamTabs(this.resolveSelectedEntry().selectorItems, selected.mediaUrl);
        this.menuEl.appendChild(bodyWrap);
      }

      const model = globalThis.AdmPanelModel
        ? globalThis.AdmPanelModel.buildPanelMenuModel(probeResult, selected)
        : {
            drmProtected: false,
            isLive: !!selected.isLive,
            isStandalone: !isManifest,
            suggestedTitle: selected.pageTitle || document.title,
            items: [{ label: selected.mediaUrl, manifestUrl: selected.mediaUrl, selection: null }],
          };

      bodyWrap.innerHTML = "";
      globalThis.AdmPanelModel?.appendEnrichedHeaderToMenu?.(bodyWrap, selected);
      if (model.drmProtected) {
        this.barBtn.classList.add("drm");
        const drmDiv = document.createElement("div");
        drmDiv.className = "adm-drm";
        drmDiv.textContent = model.drmMessage;
        bodyWrap.appendChild(drmDiv);
        this.appendSubtitleSection(false);
        this.appendMenuFooter();
        return;
      }

      if (model.isLive) {
        const banner = document.createElement("div");
        banner.className = "adm-live-banner";
        banner.textContent = `🔴 ${t("panel_live_badge", "LIVE")} · ${t("panel_record_live", "Record Live")}`;
        bodyWrap.appendChild(banner);
        if (model.liveAction && model.items.length > 1) {
          const liveBtn = document.createElement("button");
          liveBtn.type = "button";
          liveBtn.className = "adm-item live-primary";
          liveBtn.textContent = `🔴 ${t("panel_record_live", "Record Live")}`;
          liveBtn.addEventListener("click", () => {
            this.startDownload(selected, null, model.suggestedTitle, true);
            this.closeMenu();
          });
          bodyWrap.appendChild(liveBtn);
        }
      }

      let chosenAudioId = model.audioTracks?.[0]?.id || null;
      let chosenSubId = null;

      if (model.audioTracks?.length > 1) {
        const audioSel = document.createElement("select");
        audioSel.className = "adm-select";
        for (const a of model.audioTracks) {
          const opt = document.createElement("option");
          opt.value = a.id;
          opt.textContent = `${t("panel_audio_label", "Audio")}: ${a.label}`;
          audioSel.appendChild(opt);
        }
        audioSel.addEventListener("change", () => {
          chosenAudioId = audioSel.value || null;
        });
        bodyWrap.appendChild(audioSel);
      }

      if (model.subtitleTracks?.length > 0) {
        const subSel = document.createElement("select");
        subSel.className = "adm-select";
        const noneOpt = document.createElement("option");
        noneOpt.value = "";
        noneOpt.textContent = t("panel_subtitle_none", "Subtitle: None");
        subSel.appendChild(noneOpt);
        for (const st of model.subtitleTracks) {
          const opt = document.createElement("option");
          opt.value = st.id;
          opt.textContent = `${t("panel_subtitle_label", "Subtitle")}: ${st.label}`;
          subSel.appendChild(opt);
        }
        subSel.addEventListener("change", () => {
          chosenSubId = subSel.value || null;
        });
        bodyWrap.appendChild(subSel);
      }

      for (const item of model.items) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = item.isLive && model.items.length === 1 ? "adm-item live-primary" : "adm-item";
        btn.textContent = item.label;
        btn.addEventListener("click", () => {
          const attachments = this.subRenderer?.getCompanionAttachments(this.subtitlePreferences) || null;
          const sel = item.selection
            ? item.isPairedSplit
              ? { ...item.selection, audio_url: chosenAudioId ?? "", subtitle_attachments: attachments }
              : {
                  ...item.selection,
                  audio_id: item.selection.audio_only ? item.selection.audio_id : chosenAudioId,
                  subtitle_id: item.selection.audio_only ? null : chosenSubId,
                  subtitle_attachments: item.selection.audio_only ? null : attachments,
                }
            : null;
          this.startDownload(
            selected,
            sel,
            item.filename || model.suggestedTitle,
            Boolean(item.isLive || model.isLive),
            attachments
          );
          this.closeMenu();
        });
        bodyWrap.appendChild(btn);
      }

      this.appendSubtitleSection(true);
      this.appendMenuFooter();
    }

    appendStreamTabs(selectorItems, activeUrl) {
      globalThis.AdmPanelModel?.appendStreamTabsToMenu(this.menuEl, selectorItems, activeUrl, t, (url) => {
        this.selectedMediaUrl = url;
        this.renderMenu();
      });
    }

    appendMenuFooter() {
      globalThis.AdmPanelModel?.appendPanelMenuFooter(this.menuEl, t, () => this.hideForSession(), () => this.excludeCurrentSitePermanently());
    }

    startDownload(entry, selection, filenameOrTitle, isLive = false, subtitleAttachments = null) {
      chrome.runtime
        .sendMessage({
          kind: "popup_download_media",
          mediaUrl: entry.mediaUrl, mediaKind: entry.mediaKind, mime: entry.mime || null,
          sizeBytes: entry.sizeBytes ?? null, isLive: Boolean(isLive),
          pageUrl: entry.pageUrl || location.href, pageTitle: entry.pageTitle || document.title,
          filename: filenameOrTitle || entry.enrichedFilename || null,
          enrichedFilename: entry.enrichedFilename || null, enrichedCategory: entry.enrichedCategory || null,
          enrichedSubdirectory: entry.enrichedSubdirectory || null, enrichedMetadata: entry.enrichedMetadata || null,
          pairedAudioUrl: entry.pairedAudioUrl || null, selection: selection || null, subtitleAttachments,
        })
        .then((resp) => {
          const fb = globalThis.AdmPanelModel?.formatDownloadFeedback(resp, isLive, t);
          if (fb) this.showToast(fb.text, fb.isError);
        })
        .catch((err) => {
          const fb = globalThis.AdmPanelModel?.formatDownloadFeedback({ ok: false, error: String(err) }, isLive, t);
          if (fb) this.showToast(fb.text, true);
        });
    }

    bindTracking() {
      const update = () => this.refreshPosition();
      window.addEventListener("scroll", update, { passive: true, capture: true });
      window.addEventListener("resize", update, { passive: true });
      document.addEventListener("fullscreenchange", update);
      document.addEventListener("play", update, true);
      document.addEventListener("pause", update, true);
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

  window.__adm_floating_bar__ = new AdmMediaFloatingBar();
})();
