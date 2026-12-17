// Cross-platform split video + audio stream classifier, URL normalizer, and auto-pairing engine.
// Supports Douyin/TikTok (ByteDance), Bilibili (.m4s), YouTube (videoplayback), Reddit (v.redd.it),
// Vimeo, Twitter/X, and generic MSE/Range-based websites.
;(function (root) {
  const MIN_COMPANION_AUDIO_BYTES = 8 * 1024
  const YT_MUXED_ITAGS = new Set([18, 22, 37, 38, 43])
  // Tuple format: [label, codec, score, container]
  const YT_AUDIO = {
    139: ["48k AAC", "mp4a", 20, "m4a"],
    140: ["128k AAC", "mp4a", 45, "m4a"],
    141: ["256k AAC", "mp4a", 50, "m4a"],
    249: ["50k Opus", "opus", 25, "webm"],
    250: ["70k Opus", "opus", 30, "webm"],
    251: ["160k Opus", "opus", 48, "webm"],
    599: ["30k AAC", "mp4a", 15, "m4a"],
    600: ["35k Opus", "opus", 18, "webm"],
    327: ["256k AAC 5.1", "mp4a", 49, "m4a"],
    328: ["384k EAC3", "ec-3", 46, "m4a"],
  }
  const YT_VIDEO = {
    160: ["144p H.264", "avc1", 10, "mp4"],
    133: ["240p H.264", "avc1", 20, "mp4"],
    134: ["360p H.264", "avc1", 30, "mp4"],
    135: ["480p H.264", "avc1", 40, "mp4"],
    136: ["720p H.264", "avc1", 60, "mp4"],
    137: ["1080p H.264", "avc1", 80, "mp4"],
    298: ["720p60 H.264", "avc1", 65, "mp4"],
    299: ["1080p60 H.264", "avc1", 85, "mp4"],
    242: ["240p VP9", "vp9", 18, "webm"],
    243: ["360p VP9", "vp9", 28, "webm"],
    244: ["480p VP9", "vp9", 38, "webm"],
    247: ["720p VP9", "vp9", 58, "webm"],
    248: ["1080p VP9", "vp9", 78, "webm"],
    271: ["1440p VP9", "vp9", 90, "webm"],
    313: ["2160p VP9", "vp9", 98, "webm"],
    302: ["720p60 VP9", "vp9", 62, "webm"],
    303: ["1080p60 VP9", "vp9", 82, "webm"],
    308: ["1440p60 VP9", "vp9", 92, "webm"],
    315: ["2160p60 VP9", "vp9", 100, "webm"],
    394: ["144p AV1", "av01", 12, "mp4"],
    395: ["240p AV1", "av01", 22, "mp4"],
    396: ["360p AV1", "av01", 32, "mp4"],
    397: ["480p AV1", "av01", 42, "mp4"],
    398: ["720p AV1", "av01", 63, "mp4"],
    399: ["1080p AV1", "av01", 83, "mp4"],
    400: ["1440p AV1", "av01", 93, "mp4"],
    401: ["2160p AV1", "av01", 99, "mp4"],
  }
  const BILI_AUDIO = {
    30216: ["64k AAC", 25],
    30232: ["132k AAC", 40],
    30280: ["192k AAC", 48],
    30250: ["Dolby Audio", 49],
    30251: ["Hi-Res FLAC", 50],
  }
  const BILI_VIDEO = {
    30016: ["360p", 25],
    30032: ["480p", 35],
    30064: ["720p", 55],
    30077: ["1080p", 75],
    30080: ["1080p", 80],
    30102: ["1080p60", 85],
    30112: ["1080p+", 88],
    30116: ["1080p60", 86],
    30120: ["4K", 98],
    30125: ["HDR", 95],
    30126: ["Dolby Vision", 96],
    30127: ["8K", 100],
    100022: ["360p HEVC", 24],
    100023: ["480p HEVC", 34],
    100024: ["720p HEVC", 54],
    100026: ["1080p HEVC", 79],
    100027: ["1080p+ HEVC", 87],
    100028: ["1080p60 HEVC", 85],
    100029: ["4K HEVC", 97],
  }

  function safeParseUrl(raw) {
    try {
      const u = new URL(String(raw || ""))
      return /^https?:$/i.test(u.protocol) ? u : null
    } catch {
      return null
    }
  }

  function extractRegistrableDomain(hostname) {
    const parts = String(hostname || "")
      .toLowerCase()
      .split(".")
      .filter(Boolean)
    if (parts.length <= 2) return parts.join(".")
    const tail2 = parts.slice(-2).join(".")
    return /^(co|com|net|org|gov|edu)\.[a-z]{2}$/.test(tail2) && parts.length >= 3 ? parts.slice(-3).join(".") : tail2
  }

  function formatCodecLabel(raw) {
    const c = String(raw || "").toLowerCase()
    if (!c) return null
    if (c.includes("avc1") || c.includes("h264")) return "H.264"
    if (c.includes("hvc1") || c.includes("hev1") || c.includes("hevc") || c.includes("h265")) return "HEVC"
    if (c.includes("av01") || c.includes("av1")) return "AV1"
    if (c.includes("vp09") || c.includes("vp9")) return "VP9"
    if (c.includes("vp08") || c.includes("vp8")) return "VP8"
    if (c.includes("mp4a") || c.includes("aac")) return "AAC"
    if (c.includes("opus")) return "Opus"
    if (c.includes("flac")) return "FLAC"
    if (c.includes("mp3")) return "MP3"
    return null
  }

  function extractUrlExt(pathname) {
    const seg =
      String(pathname || "")
        .split("/")
        .pop() || ""
    const dot = seg.lastIndexOf(".")
    return dot > 0 && dot < seg.length - 1 ? seg.slice(dot + 1).toLowerCase() : ""
  }

  function containerFamily(container) {
    const c = String(container || "").toLowerCase()
    if (c === "mp4" || c === "m4v" || c === "m4a" || c === "m4s" || c === "aac") return "mp4"
    if (c === "webm" || c === "weba" || c === "opus" || c === "ogg") return "webm"
    return c || "other"
  }

  /**
   * Strip MSE chunk-range query parameters (e.g., YouTube `range`/`rn`/`rbuf`) for full-stream
   * downloads and deduplication while preserving signed CDN URLs verbatim.
   */
  function normalizeStreamUrl(rawUrl) {
    const u = safeParseUrl(rawUrl)
    if (!u) return { canonicalUrl: String(rawUrl || ""), sizeHint: null }
    u.hash = ""
    const clen = u.searchParams.get("clen")
    const sizeHint = clen && /^\d+$/.test(clen) && Number(clen) > 0 ? Number(clen) : null
    const host = u.hostname.toLowerCase()

    if (host.endsWith("googlevideo.com") && u.pathname.includes("/videoplayback")) {
      for (const k of ["range", "rn", "rbuf", "ump", "srfvp", "alr", "potc"]) u.searchParams.delete(k)
      return { canonicalUrl: u.toString(), sizeHint }
    }
    const hasSig = ["signature", "sig", "sign", "auth_key", "token"].some((k) => u.searchParams.has(k))
    if (!hasSig && u.searchParams.has("bytestart") && u.searchParams.has("byteend")) {
      u.searchParams.delete("bytestart")
      u.searchParams.delete("byteend")
    }
    return { canonicalUrl: u.toString(), sizeHint }
  }

  function finish(base, fields) {
    return Object.assign(base, fields)
  }

  function analyzeStreamTrack(rawUrl, contentType = "", extra = {}) {
    const { canonicalUrl, sizeHint } = normalizeStreamUrl(rawUrl)
    const u = safeParseUrl(canonicalUrl)
    const ctFull = String(contentType || "")
      .trim()
      .toLowerCase()
    const ct = ctFull.split(";")[0].trim()
    const codecsParam = (ctFull.match(/codecs\s*=\s*"?([^";]+)"?/i) || [])[1] || ""

    const base = {
      canonicalUrl,
      role: "muxed_or_unknown",
      platform: "generic",
      groupKey: null,
      batchKey: null,
      codec: formatCodecLabel(codecsParam),
      container: null,
      kindHint: null,
      label: null,
      qualityScore: 0,
      sizeHint,
      isSplitStream: false,
    }
    if (!u) return base

    const host = u.hostname.toLowerCase()
    base.rootDomain = extractRegistrableDomain(host)
    const path = u.pathname
    const pathLower = path.toLowerCase()
    const ext = extractUrlExt(pathLower)

    // 1. Douyin / TikTok / ByteDance VOD split streams
    const isByteHost = /(?:^|\.)(douyinvod|tiktokv|tiktokcdn|bytevcloud|toutiaovod|zjcdn)\.com$/.test(host)
    const mVid = path.match(/\/media-video-([a-z0-9]+)/i)
    const mAud = path.match(/\/media-audio-([^/?#]+)/i)
    const qMimeType = (u.searchParams.get("mime_type") || "").toLowerCase()
    if (isByteHost || mVid || mAud) {
      base.platform = "douyin"
      const fid = u.searchParams.get("fid")
      const traceL = u.searchParams.get("l")
      if (fid) base.groupKey = `dy:fid:${fid}`
      // `l=` is the feed API request logid shared across all videos in one recommendation batch;
      // treat it as a weak batch hint rather than an exact single-video group key.
      if (traceL && traceL.length >= 14) base.batchKey = `dy:l:${traceL.slice(0, 20)}`
      const br = Number(u.searchParams.get("br") || u.searchParams.get("bt") || 0)
      if (mAud || qMimeType.startsWith("audio_") || ct.startsWith("audio/")) {
        const codec = formatCodecLabel(mAud?.[1] || codecsParam) || "AAC"
        const container = qMimeType.includes("webm") || ct.includes("webm") ? "webm" : "m4a"
        return finish(base, {
          role: "audio_only",
          isSplitStream: true,
          codec,
          container,
          kindHint: container,
          label: br > 0 ? `${Math.round(br)}k ${codec}` : `${codec} 音频`,
          qualityScore: br > 0 ? Math.min(50, Math.round(br / 4)) : 35,
        })
      }
      if (mVid) {
        const codec = formatCodecLabel(mVid[1]) || mVid[1].toUpperCase()
        const container = qMimeType.includes("webm") || ct.includes("webm") ? "webm" : "mp4"
        return finish(base, {
          role: "video_only",
          isSplitStream: true,
          codec,
          container,
          kindHint: container,
          label: codec,
          qualityScore: (codec === "H.264" ? 65 : 60) + Math.min(35, Math.round(br / 150)),
        })
      }
      if (qMimeType.startsWith("video_")) {
        const container = qMimeType.includes("webm") ? "webm" : "mp4"
        return finish(base, { container, kindHint: container })
      }
    }

    // 2. Bilibili DASH .m4s split streams
    const isBiliHost = /(?:^|\.)bilivideo\.(com|cn)$/.test(host) || pathLower.includes("/upgcxcode/")
    const biliMatch = path.match(/([^/]+?)-(\d+)-(\d+)\.m4s$/i)
    if (isBiliHost || (ext === "m4s" && biliMatch)) {
      base.platform = "bilibili"
      if (biliMatch) {
        const qn = Number(biliMatch[3])
        base.groupKey = `bili:${biliMatch[1]}`
        if (BILI_AUDIO[qn] || ct.startsWith("audio/")) {
          const [label, score] = BILI_AUDIO[qn] || ["AAC", 35]
          return finish(base, {
            role: "audio_only",
            isSplitStream: true,
            codec: label.includes("FLAC") ? "FLAC" : "AAC",
            container: "m4a",
            kindHint: "m4a",
            label,
            qualityScore: score,
          })
        }
        if (BILI_VIDEO[qn] || qn >= 30000 || ct.startsWith("video/")) {
          const [label, score] = BILI_VIDEO[qn] || [`qn:${qn}`, 50]
          return finish(base, {
            role: "video_only",
            isSplitStream: true,
            codec: label.includes("HEVC") ? "HEVC" : "H.264",
            container: "mp4",
            kindHint: "mp4",
            label,
            qualityScore: score,
          })
        }
      }
      if (ext === "m4s") {
        const dirKey = path.slice(0, Math.max(0, path.lastIndexOf("/")))
        base.groupKey = dirKey ? `bili:${dirKey}` : null
        return ct.startsWith("audio/")
          ? finish(base, {
              role: "audio_only",
              isSplitStream: true,
              container: "m4a",
              kindHint: "m4a",
              label: "AAC",
              qualityScore: 35,
            })
          : finish(base, {
              role: "video_only",
              isSplitStream: true,
              container: "mp4",
              kindHint: "mp4",
              qualityScore: 50,
            })
      }
    }

    // 3. YouTube googlevideo /videoplayback adaptive streams
    if (host.endsWith("googlevideo.com") && pathLower.includes("/videoplayback")) {
      base.platform = "youtube"
      const itag = Number(u.searchParams.get("itag") || 0)
      const qMime = (u.searchParams.get("mime") || ct).toLowerCase()
      const ei = u.searchParams.get("ei")
      const vidId = u.searchParams.get("id")
      if (ei) base.groupKey = `yt:ei:${ei}`
      else if (vidId) base.groupKey = `yt:id:${vidId}`
      if (YT_MUXED_ITAGS.has(itag)) {
        const c = qMime.includes("webm") ? "webm" : "mp4"
        return finish(base, { role: "muxed_or_unknown", container: c, kindHint: c })
      }
      if (YT_AUDIO[itag] || qMime.startsWith("audio/")) {
        const [label, codec, score, container] =
          YT_AUDIO[itag] ||
          (qMime.includes("webm") ? ["Opus Audio", "opus", 35, "webm"] : ["AAC Audio", "mp4a", 35, "m4a"])
        return finish(base, {
          role: "audio_only",
          isSplitStream: true,
          codec: formatCodecLabel(codec),
          container,
          kindHint: container,
          label,
          qualityScore: score,
        })
      }
      if (YT_VIDEO[itag] || qMime.startsWith("video/")) {
        const [label, codec, score, container] =
          YT_VIDEO[itag] ||
          (qMime.includes("webm") ? ["WebM Video", "vp9", 50, "webm"] : ["MP4 Video", "avc1", 50, "mp4"])
        return finish(base, {
          role: "video_only",
          isSplitStream: true,
          codec: formatCodecLabel(codec),
          container,
          kindHint: container,
          label,
          qualityScore: score,
        })
      }
    }

    // 4. Reddit v.redd.it DASH split streams
    if (host === "v.redd.it") {
      base.platform = "reddit"
      const postId = path.split("/").filter(Boolean)[0] || ""
      if (postId) base.groupKey = `reddit:${postId}`
      if (/DASH_AUDIO|\/audio(?:\.|$)/i.test(path)) {
        return finish(base, {
          role: "audio_only",
          isSplitStream: true,
          codec: "AAC",
          container: "m4a",
          kindHint: "m4a",
          label: "AAC Audio",
          qualityScore: 40,
        })
      }
      const dashH = path.match(/DASH_(\d+)/i)
      if (dashH) {
        const h = Number(dashH[1])
        return finish(base, {
          role: "video_only",
          isSplitStream: true,
          codec: "H.264",
          container: "mp4",
          kindHint: "mp4",
          label: `${h}p`,
          qualityScore: Math.min(100, Math.round(h / 12)),
        })
      }
    }

    // 5. Generic cross-platform MSE / HTTP audio & video split stream classification
    const segs = path.split("/").filter(Boolean)
    if (segs.length >= 2) {
      const parentParts = segs.slice(0, -1)
      const lastDir = parentParts[parentParts.length - 1]?.toLowerCase() || ""
      const groupParts =
        (lastDir === "video" || lastDir === "audio") && parentParts.length >= 2 ? parentParts.slice(0, -1) : parentParts
      if (groupParts.length >= 1) base.groupKey = `dir:${u.origin}/${groupParts.join("/")}`
    }

    const qType = (
      u.searchParams.get("mime") ||
      u.searchParams.get("mime_type") ||
      u.searchParams.get("type") ||
      u.searchParams.get("track") ||
      ""
    ).toLowerCase()

    const isGenericAudio =
      ct.startsWith("audio/") ||
      ["m4a", "aac", "mp3", "opus", "ogg", "oga", "flac", "wav", "weba"].includes(ext) ||
      qType.startsWith("audio") ||
      /(?:^|[/_.-])(audio|sound)[/_.-]/i.test(pathLower) ||
      (/mp4a/i.test(pathLower) && !/(avc1|hvc1|hev1|av01|vp9|video)/i.test(pathLower))

    if (isGenericAudio) {
      let container = "m4a"
      let codec = base.codec || "AAC"
      if (ct.includes("webm") || ext === "weba" || qType.includes("webm")) {
        container = "webm"
        codec = base.codec || "Opus"
      } else if (ct.includes("mpeg") || ext === "mp3") {
        container = "mp3"
        codec = base.codec || "MP3"
      } else if (ct.includes("ogg") || ct.includes("opus") || ext === "ogg" || ext === "opus") {
        container = ext === "opus" ? "opus" : "ogg"
        codec = base.codec || "Opus"
      } else if (ct.includes("flac") || ext === "flac") {
        container = "flac"
        codec = base.codec || "FLAC"
      } else if (ct.includes("aac") || ext === "aac") {
        container = "aac"
        codec = base.codec || "AAC"
      }
      return finish(base, {
        role: "audio_only",
        isSplitStream: true,
        codec,
        container,
        kindHint: container,
        label: base.label || `${codec} 音频`,
        qualityScore: container === "m4a" ? 40 : 32,
      })
    }

    const isGenericVideo =
      ct.startsWith("video/") ||
      ["mp4", "m4v", "m4s", "webm", "mkv", "flv", "ts"].includes(ext) ||
      qType.startsWith("video")

    if (isGenericVideo) {
      const container =
        ct.includes("webm") || ext === "webm"
          ? "webm"
          : ct.includes("matroska") || ext === "mkv"
            ? "mkv"
            : ct.includes("flv") || ext === "flv"
              ? "flv"
              : ct.includes("mp2t") || ext === "ts"
                ? "ts"
                : "mp4"
      const explicitVideoOnly =
        ext === "m4v" ||
        ext === "m4s" ||
        qType === "video" ||
        qType === "video_only" ||
        /(?:^|[/_.-])(video[-_]?only|noaudio|dash[_-]\d+|avc1|hvc1|hev1|av01|vp0?9)(?:[/_.-]|$)/i.test(pathLower) ||
        (codecsParam &&
          /(avc1|hvc1|hev1|av01|vp0?9|vp8)/i.test(codecsParam) &&
          !/(mp4a|opus|vorbis|aac|ac-3|ec-3)/i.test(codecsParam))
      const resMatch = pathLower.match(/(?:^|[_/.-])(2160|1440|1080|720|540|480|360)p?(?:[_/.-]|$)/)
      const label = resMatch ? (base.codec ? `${resMatch[1]}p ${base.codec}` : `${resMatch[1]}p`) : base.codec
      return finish(base, {
        role: explicitVideoOnly ? "video_only" : "muxed_or_unknown",
        isSplitStream: explicitVideoOnly,
        container,
        kindHint: container,
        label,
        qualityScore: resMatch ? Math.min(100, Math.round(Number(resMatch[1]) / 12)) : 0,
      })
    }

    if (extra.mediaKind) base.container = String(extra.mediaKind).toLowerCase()
    return base
  }

  function extractPageKey(pageUrl) {
    if (!pageUrl) return ""
    try {
      const u = new URL(pageUrl)
      return `${u.origin}${u.pathname}${u.search}`
    } catch {
      return String(pageUrl)
    }
  }

  function samePageContext(aPageUrl, bPageUrl) {
    if (!aPageUrl || !bPageUrl) return true
    if (aPageUrl === bPageUrl) return true
    return extractPageKey(aPageUrl) === extractPageKey(bPageUrl)
  }

  function buildPairingDescriptor(entry, pageKeyOverride) {
    const meta = entry.trackMeta || analyzeStreamTrack(entry.mediaUrl, entry.mime || "")
    let rootDomain = meta.rootDomain
    if (rootDomain === undefined) {
      const u = safeParseUrl(entry.mediaUrl)
      rootDomain = u ? extractRegistrableDomain(u.hostname) : ""
    }
    return {
      entry,
      meta,
      pageKey: pageKeyOverride !== undefined ? pageKeyOverride : extractPageKey(entry.pageUrl),
      rootDomain,
      fam: containerFamily(meta.container || entry.mediaKind),
      blob: entry.boundBlobUrl || null,
      detectedAt: Number(entry.detectedAt) || 0,
      audioLabel: meta.role === "audio_only" ? formatAudioOptionLabel(entry) : null,
    }
  }

  function scoreDescriptors(vDesc, aDesc) {
    const videoEntry = vDesc.entry
    const audioEntry = aDesc.entry
    if (!videoEntry || !audioEntry || videoEntry.mediaUrl === audioEntry.mediaUrl) return -1
    if (vDesc.pageKey && aDesc.pageKey && vDesc.pageKey !== aDesc.pageKey) return -1
    const vMeta = vDesc.meta
    const aMeta = aDesc.meta
    if (aMeta.role !== "audio_only") return -1

    let score = 0
    const sameGroup = Boolean(vMeta.groupKey && aMeta.groupKey && vMeta.groupKey === aMeta.groupKey)
    const sameBatch = Boolean(vMeta.batchKey && aMeta.batchKey && vMeta.batchKey === aMeta.batchKey)
    if (sameGroup) score += 1000
    else if (sameBatch) score += 150
    if (vMeta.platform !== "generic" && vMeta.platform === aMeta.platform) score += 250

    if (vDesc.blob && aDesc.blob) {
      if (vDesc.blob !== aDesc.blob) return -1
      score += 10000
    } else if (aDesc.blob && !vDesc.blob) {
      // Never steal an audio track already bound to another video element's MediaSource.
      return -1
    } else if (vDesc.blob && !aDesc.blob && !sameGroup) {
      // When the video already has an active MSE blob binding, avoid grabbing an unbound audio
      // from another preloaded card unless an exact strong groupKey (e.g. fid/cid) matches.
      return -1
    }

    const sameRoot = Boolean(vDesc.rootDomain && aDesc.rootDomain && vDesc.rootDomain === aDesc.rootDomain)
    if (sameRoot) score += 120

    const vFam = vDesc.fam
    const aFam = aDesc.fam
    const compat = vFam === aFam
    score += vFam === "mp4" && aFam === "mp4" ? 180 : vFam === "webm" && aFam === "webm" ? 150 : 20

    const vt = vDesc.detectedAt
    const at = aDesc.detectedAt
    const dt = vt > 0 && at > 0 ? Math.abs(vt - at) : 0
    if (dt <= 3000) score += 220
    else if (dt <= 10000) score += 140
    else if (dt <= 30000) score += 60
    else if (dt > 120000 && !sameGroup) score -= 120

    score += Math.min(50, Math.max(0, Number(aMeta.qualityScore) || 0))

    const strongForUnknown =
      sameGroup ||
      sameBatch ||
      (sameRoot && compat && dt <= 10000 && (vMeta.platform !== "generic" || (vt > 0 && at > 0)))
    return vMeta.role !== "video_only" && !strongForUnknown ? -1 : score
  }

  function scoreAudioCandidate(videoEntry, audioEntry) {
    if (!videoEntry || !audioEntry || videoEntry.mediaUrl === audioEntry.mediaUrl) return -1
    if (!samePageContext(videoEntry.pageUrl, audioEntry.pageUrl)) return -1
    return scoreDescriptors(buildPairingDescriptor(videoEntry), buildPairingDescriptor(audioEntry))
  }

  function formatAudioOptionLabel(audioEntry) {
    const meta = audioEntry.trackMeta || analyzeStreamTrack(audioEntry.mediaUrl, audioEntry.mime || "")
    const parts = [meta.label || String(audioEntry.mediaKind || "AUDIO").toUpperCase()]
    if (audioEntry.sizeBytes > 0) {
      parts.push(
        audioEntry.sizeBytes >= 1024 * 1024
          ? `${(audioEntry.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
          : `${Math.round(audioEntry.sizeBytes / 1024)} KB`,
      )
    }
    return parts.join(" · ")
  }

  const SKIP_PAIR_KINDS = new Set(["hls", "dash", "srt", "vtt"])

  function pairTabMediaEntries(entries) {
    const list = Array.from(entries || []).filter((e) => e && e.mediaUrl)
    const videoDescs = []
    const allAudioDescs = []
    const audioByPage = new Map()
    const unboundPageAudios = []
    const pageKeyCache = new Map()

    for (let i = 0; i < list.length; i++) {
      const entry = list[i]
      const kind = String(entry.mediaKind || "").toLowerCase()
      if (SKIP_PAIR_KINDS.has(kind)) continue
      if (!entry.trackMeta) entry.trackMeta = analyzeStreamTrack(entry.mediaUrl, entry.mime || "", { mediaKind: kind })
      entry.trackRole = entry.trackMeta.role
      if (!entry.label && entry.trackMeta.label) entry.label = entry.trackMeta.label
      const rawPageUrl = entry.pageUrl || ""
      let pageKey = pageKeyCache.get(rawPageUrl)
      if (pageKey === undefined) {
        pageKey = extractPageKey(rawPageUrl)
        pageKeyCache.set(rawPageUrl, pageKey)
      }
      const desc = buildPairingDescriptor(entry, pageKey)
      if (entry.trackMeta.role === "audio_only") {
        allAudioDescs.push(desc)
        if (pageKey) {
          let bucket = audioByPage.get(pageKey)
          if (!bucket) {
            bucket = []
            audioByPage.set(pageKey, bucket)
          }
          bucket.push(desc)
        } else {
          unboundPageAudios.push(desc)
        }
      } else {
        videoDescs.push(desc)
      }
    }

    const changed = []
    for (let i = 0; i < videoDescs.length; i++) {
      const vDesc = videoDescs[i]
      const entry = vDesc.entry
      const ranked = []
      if (vDesc.pageKey) {
        const samePageAudios = audioByPage.get(vDesc.pageKey)
        if (samePageAudios) {
          for (let j = 0; j < samePageAudios.length; j++) {
            const aDesc = samePageAudios[j]
            const score = scoreDescriptors(vDesc, aDesc)
            if (score > 0) ranked.push({ desc: aDesc, score })
          }
        }
        for (let j = 0; j < unboundPageAudios.length; j++) {
          const aDesc = unboundPageAudios[j]
          const score = scoreDescriptors(vDesc, aDesc)
          if (score > 0) ranked.push({ desc: aDesc, score })
        }
      } else {
        for (let j = 0; j < allAudioDescs.length; j++) {
          const aDesc = allAudioDescs[j]
          const score = scoreDescriptors(vDesc, aDesc)
          if (score > 0) ranked.push({ desc: aDesc, score })
        }
      }
      if (ranked.length > 1) ranked.sort((a, b) => b.score - a.score)

      const best = ranked[0]?.desc || null
      const nextUrl = best ? best.entry.mediaUrl : null
      const nextLabel = best ? best.audioLabel : null
      const nextCandidates = ranked.slice(0, 6).map((x) => ({
        url: x.desc.entry.mediaUrl,
        label: x.desc.audioLabel,
        kind: x.desc.entry.mediaKind || "m4a",
        sizeBytes: x.desc.entry.sizeBytes ?? null,
      }))
      const prevSig = `${entry.pairedAudioUrl || ""}|${(entry.candidateAudioTracks || []).map((c) => c.url).join(",")}`
      const nextSig = `${nextUrl || ""}|${nextCandidates.map((c) => c.url).join(",")}`
      entry.pairedAudioUrl = nextUrl
      entry.pairedAudioLabel = nextLabel
      entry.candidateAudioTracks = nextCandidates
      if (prevSig !== nextSig) changed.push(entry)
    }
    return changed
  }

  function isCompanionAudioEligible(trackMeta, sizeBytes) {
    if (!trackMeta || trackMeta.role !== "audio_only") return false
    return sizeBytes == null || (Number.isFinite(sizeBytes) && sizeBytes >= MIN_COMPANION_AUDIO_BYTES)
  }

  function classifySniffedCandidate(url, contentType, textHead, rawSettings, sizeBytes, filterApi) {
    const trackMeta = analyzeStreamTrack(url, contentType)
    const effectiveUrl = trackMeta.canonicalUrl || url
    const effectiveSize = sizeBytes != null ? sizeBytes : trackMeta.sizeHint
    const classified = filterApi
      ? filterApi.classifyMediaWithSettings(effectiveUrl, contentType, textHead, rawSettings, effectiveSize)
      : null
    if (classified) return { ...classified, mediaUrl: effectiveUrl, sizeBytes: effectiveSize, trackMeta }
    if (!trackMeta.isSplitStream || !trackMeta.kindHint) return null
    if (trackMeta.role === "audio_only") {
      if (!isCompanionAudioEligible(trackMeta, effectiveSize)) return null
      return {
        kind: trackMeta.kindHint,
        category: "audio",
        isManifest: false,
        isSubtitle: false,
        isAudio: true,
        isDrmHint: false,
        isLive: false,
        mediaUrl: effectiveUrl,
        sizeBytes: effectiveSize,
        trackMeta,
      }
    }
    if (trackMeta.role === "video_only") {
      const cfg = filterApi ? filterApi.normalizeMediaPanelSettings(rawSettings) : { min_size_kb: 512 }
      const minBytes = Math.max(0, Number(cfg.min_size_kb) || 0) * 1024
      if (effectiveSize != null && effectiveSize >= 0 && effectiveSize < minBytes) return null
      return {
        kind: trackMeta.kindHint,
        category: "video",
        isManifest: false,
        isSubtitle: false,
        isAudio: false,
        isDrmHint: false,
        isLive: false,
        mediaUrl: effectiveUrl,
        sizeBytes: effectiveSize,
        trackMeta,
      }
    }
    return null
  }

  const api = {
    MIN_COMPANION_AUDIO_BYTES,
    normalizeStreamUrl,
    analyzeStreamTrack,
    scoreAudioCandidate,
    pairTabMediaEntries,
    isCompanionAudioEligible,
    classifySniffedCandidate,
    containerFamily,
  }
  root.AdmStreamPairing = api
  if (typeof module !== "undefined" && module.exports) module.exports = api
})(typeof globalThis !== "undefined" ? globalThis : self)
