// Page MAIN-world non-destructive MSE MediaSource <-> real Media Stream URL binder.
// Matches fetch/XHR binary stream chunks to SourceBuffer.appendBuffer() via fast head/box
// fingerprints so multi-video SPA feeds always lock onto the actively playing <video>.
(() => {
  if (window.__adm_mse_hook__) return;
  const BLOB_BINDING_CHANNEL = "__ADM_BLOB_BINDING__";
  const fpToMedia = new Map();
  const msToBlob = new WeakMap();
  const msPending = new WeakMap();
  const sbToMs = new WeakMap();
  const sbToMime = new WeakMap();

  function bufFingerprints(input) {
    const u8 =
      input instanceof Uint8Array
        ? input
        : ArrayBuffer.isView(input)
        ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
        : input instanceof ArrayBuffer
        ? new Uint8Array(input)
        : null;
    if (!u8 || u8.length < 16) return [];
    const hex = (off) => {
      const end = Math.min(u8.length, off + 32);
      if (end - off < 16) return "";
      let s = "";
      for (let i = off; i < end; i++) s += u8[i].toString(16).padStart(2, "0");
      return s;
    };
    const out = [hex(0)].filter(Boolean);
    const lim = Math.min(u8.length - 32, 4096);
    for (let i = 4; i < lim; i++) {
      if (
        u8[i] === 0x6d &&
        ((u8[i + 1] === 0x6f && u8[i + 2] === 0x6f && (u8[i + 3] === 0x66 || u8[i + 3] === 0x76)) ||
          (u8[i + 1] === 0x64 && u8[i + 2] === 0x61 && u8[i + 3] === 0x74))
      ) {
        const fp = hex(i - 4);
        if (fp && !out.includes(fp)) out.push(fp);
        if (out.length >= 3) break;
      }
    }
    return out;
  }

  function recordChunk(url, ct, buf) {
    for (const fp of bufFingerprints(buf)) {
      fpToMedia.set(fp, { url, ct });
      if (fpToMedia.size > 320) fpToMedia.delete(fpToMedia.keys().next().value);
    }
  }

  function emitBinding(blobUrl, mediaUrl, mime) {
    try {
      window.postMessage(
        { channel: BLOB_BINDING_CHANNEL, blobUrl, mediaUrl, mime: mime || "" },
        "*"
      );
    } catch {}
  }

  if (typeof URL !== "undefined" && typeof URL.createObjectURL === "function") {
    const origCreate = URL.createObjectURL;
    URL.createObjectURL = function (obj) {
      const blobUrl = origCreate.apply(this, arguments);
      try {
        if (typeof MediaSource !== "undefined" && obj instanceof MediaSource && blobUrl) {
          msToBlob.set(obj, blobUrl);
          const pending = msPending.get(obj);
          if (pending) {
            for (const [mUrl, mime] of pending) emitBinding(blobUrl, mUrl, mime);
            msPending.delete(obj);
          }
        }
      } catch {}
      return blobUrl;
    };
  }

  if (typeof MediaSource !== "undefined" && MediaSource.prototype?.addSourceBuffer) {
    const origAddSb = MediaSource.prototype.addSourceBuffer;
    MediaSource.prototype.addSourceBuffer = function (mime) {
      const sb = origAddSb.apply(this, arguments);
      try {
        sbToMs.set(sb, this);
        sbToMime.set(sb, String(mime || ""));
      } catch {}
      return sb;
    };
  }

  if (typeof SourceBuffer !== "undefined" && SourceBuffer.prototype?.appendBuffer) {
    const origAppend = SourceBuffer.prototype.appendBuffer;
    SourceBuffer.prototype.appendBuffer = function (data) {
      try {
        const ms = sbToMs.get(this);
        if (ms && data) {
          for (const fp of bufFingerprints(data)) {
            const hit = fpToMedia.get(fp);
            if (!hit) continue;
            const mime = sbToMime.get(this) || hit.ct;
            const blobUrl = msToBlob.get(ms);
            if (blobUrl) emitBinding(blobUrl, hit.url, mime);
            else {
              let p = msPending.get(ms);
              if (!p) {
                p = new Map();
                msPending.set(ms, p);
              }
              p.set(hit.url, mime);
            }
            break;
          }
        }
      } catch {}
      return origAppend.apply(this, arguments);
    };
  }

  window.__adm_mse_hook__ = { recordChunk };
})();
