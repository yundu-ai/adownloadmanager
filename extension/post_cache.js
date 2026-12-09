// Short-lived in-memory cache of recent POST request bodies captured via
// `chrome.webRequest.onBeforeRequest(["requestBody"])` so ADM can take over
// form-submitted file downloads with the exact POST method and payload.

class PostRequestCache {
  constructor({ ttlMs = 60_000, maxEntries = 100, maxBodyBytes = 2 * 1024 * 1024 } = {}) {
    this.ttlMs = ttlMs;
    this.maxEntries = maxEntries;
    this.maxBodyBytes = maxBodyBytes;
    this.byUrl = new Map(); // url -> entry
    this.byRequestId = new Map(); // requestId -> entry
  }

  record(details) {
    if (!details || String(details.method || "").toUpperCase() !== "POST") return;
    if (!details.url || !details.requestBody) return;

    const encoded = encodeRequestBody(details.requestBody, this.maxBodyBytes);
    if (!encoded) return;

    const now = Date.now();
    this.prune(now);

    const entry = {
      url: details.url,
      requestId: details.requestId,
      method: "POST",
      postBodyB64: encoded.base64,
      contentType: encoded.contentType,
      isFormEncoded: encoded.isFormEncoded,
      ts: now,
    };

    // Refresh insertion order for LRU eviction.
    this.byUrl.delete(details.url);
    this.byUrl.set(details.url, entry);
    if (details.requestId) {
      this.byRequestId.set(details.requestId, entry);
    }

    while (this.byUrl.size > this.maxEntries) {
      const oldestKey = this.byUrl.keys().next().value;
      const oldest = this.byUrl.get(oldestKey);
      this.byUrl.delete(oldestKey);
      if (oldest?.requestId) this.byRequestId.delete(oldest.requestId);
    }
  }

  attachContentType(details) {
    if (!details?.requestId || !Array.isArray(details.requestHeaders)) return;
    const entry = this.byRequestId.get(details.requestId);
    // Keep synthetic application/x-www-form-urlencoded when body was serialized from formData,
    // so an original multipart/form-data header cannot mismatch the re-encoded body.
    if (!entry || entry.isFormEncoded) return;
    const ct = details.requestHeaders.find(
      (h) => String(h.name || "").toLowerCase() === "content-type"
    );
    if (ct?.value) {
      entry.contentType = ct.value;
    }
  }

  consume(url, finalUrl) {
    const now = Date.now();
    this.prune(now);

    for (const candidate of [url, finalUrl]) {
      if (!candidate) continue;
      const entry = this.byUrl.get(candidate);
      if (entry && now - entry.ts <= this.ttlMs) {
        this.byUrl.delete(candidate);
        if (entry.requestId) this.byRequestId.delete(entry.requestId);
        return entry;
      }
    }
    return null;
  }

  prune(now = Date.now()) {
    for (const [key, entry] of this.byUrl) {
      if (now - entry.ts > this.ttlMs) {
        this.byUrl.delete(key);
        if (entry.requestId) this.byRequestId.delete(entry.requestId);
      }
    }
  }
}

function encodeRequestBody(requestBody, maxBodyBytes) {
  if (requestBody.formData) {
    const params = new URLSearchParams();
    for (const [key, values] of Object.entries(requestBody.formData)) {
      if (Array.isArray(values)) {
        for (const v of values) params.append(key, String(v));
      } else if (values != null) {
        params.append(key, String(values));
      }
    }
    const bytes = new TextEncoder().encode(params.toString());
    if (bytes.byteLength > maxBodyBytes) return null;
    return {
      base64: bytesToBase64(bytes),
      contentType: "application/x-www-form-urlencoded",
      isFormEncoded: true,
    };
  }

  if (Array.isArray(requestBody.raw) && requestBody.raw.length > 0) {
    let totalLen = 0;
    const parts = [];
    for (const part of requestBody.raw) {
      if (part?.bytes) {
        const view = new Uint8Array(part.bytes);
        totalLen += view.byteLength;
        if (totalLen > maxBodyBytes) return null;
        parts.push(view);
      }
    }
    if (parts.length === 0) return null;
    const merged = new Uint8Array(totalLen);
    let offset = 0;
    for (const p of parts) {
      merged.set(p, offset);
      offset += p.byteLength;
    }
    return {
      base64: bytesToBase64(merged),
      contentType: null,
      isFormEncoded: false,
    };
  }

  return null;
}

function bytesToBase64(bytes) {
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode.apply(null, slice);
  }
  return btoa(binary);
}
