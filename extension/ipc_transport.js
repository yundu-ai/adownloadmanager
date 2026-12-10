// Dual-channel IPC transport for ADM browser extensions (WebSocket primary + Native Messaging fallback).
class AdmIpcTransport {
  constructor({ defaultWsUrl, nativeHost, onEnvelope, onConnected, onDisconnect }) {
    this.defaultWsUrl = defaultWsUrl;
    this.wsUrl = defaultWsUrl;
    this.nativeHost = nativeHost;
    this.onEnvelope = onEnvelope;
    this.onConnected = onConnected;
    this.onDisconnect = onDisconnect;
    this.mode = "disconnected";
    this.ws = null;
    this.port = null;
    this.seq = 1;
    this.pending = new Map();
    this.authToken = null;
    this.keepaliveTimer = null;
  }

  async connect() {
    this.disconnect();
    const wsOk = await this.tryWebSocket(1500);
    if (wsOk) return;
    this.connectNativeFallback();
  }

  tryWebSocket(timeoutMs) {
    return new Promise((resolve) => {
      const url = this.authToken
        ? `${this.wsUrl}/?token=${encodeURIComponent(this.authToken)}`
        : this.wsUrl;
      let settled = false;
      const done = (ok) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(ok);
      };

      let ws;
      try {
        ws = new WebSocket(url, "adm.v1");
      } catch {
        return done(false);
      }

      const timer = setTimeout(() => {
        try { ws.close(); } catch {}
        done(false);
      }, timeoutMs);

      ws.onopen = () => {
        this.ws = ws;
        this.mode = "ws";
        this.startKeepalive();
        this.onConnected?.();
        done(true);
      };
      ws.onmessage = (ev) => {
        try {
          this.dispatchIncoming(JSON.parse(ev.data));
        } catch {}
      };
      ws.onerror = () => done(false);
      ws.onclose = () => {
        if (this.ws === ws) {
          this.ws = null;
          this.mode = "disconnected";
          this.rejectAllPending("ws closed");
          this.onDisconnect?.();
          this.scheduleReconnect();
        }
      };
    });
  }

  connectNativeFallback() {
    try {
      const port = chrome.runtime.connectNative(this.nativeHost);
      this.port = port;
      this.mode = "native";
      port.onMessage.addListener((env) => this.dispatchIncoming(env));
      port.onDisconnect.addListener(() => {
        if (this.port === port) {
          this.port = null;
          this.mode = "disconnected";
          this.rejectAllPending("native host disconnected");
          this.onDisconnect?.();
          this.scheduleReconnect();
        }
      });
      this.startKeepalive();
      this.onConnected?.();
    } catch {
      this.mode = "disconnected";
      this.scheduleReconnect();
    }
  }

  startKeepalive() {
    if (this.keepaliveTimer) clearInterval(this.keepaliveTimer);
    this.keepaliveTimer = setInterval(() => {
      if (this.mode !== "disconnected") {
        this.request({ type: "ping" }, 4000).catch(() => {});
      }
    }, 15000);
  }

  disconnect() {
    if (this.keepaliveTimer) {
      clearInterval(this.keepaliveTimer);
      this.keepaliveTimer = null;
    }
    if (this.ws) {
      try { this.ws.close(); } catch {}
      this.ws = null;
    }
    if (this.port) {
      try { this.port.disconnect(); } catch {}
      this.port = null;
    }
    this.mode = "disconnected";
  }

  scheduleReconnect() {
    setTimeout(() => {
      if (this.mode === "disconnected") this.connect();
    }, 5000);
  }

  request(body, timeoutMs = 5000) {
    return new Promise((resolve, reject) => {
      if (this.mode === "disconnected") {
        return reject(new Error("ADM daemon disconnected"));
      }
      const seq = this.seq++;
      const env = { seq, ...body };
      const timer = setTimeout(() => {
        this.pending.delete(seq);
        reject(new Error(`IPC timeout for seq ${seq}`));
      }, timeoutMs);
      this.pending.set(seq, { resolve, reject, timer });

      try {
        if (this.mode === "ws" && this.ws?.readyState === WebSocket.OPEN) {
          this.ws.send(JSON.stringify(env));
        } else if (this.mode === "native" && this.port) {
          this.port.postMessage(env);
        } else {
          throw new Error("transport not ready");
        }
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(seq);
        reject(err);
      }
    });
  }

  dispatchIncoming(env) {
    if (!env) return;
    if (env.reply_to != null && this.pending.has(env.reply_to)) {
      const p = this.pending.get(env.reply_to);
      this.pending.delete(env.reply_to);
      clearTimeout(p.timer);
      p.resolve(env);
      return;
    }
    this.onEnvelope?.(env);
  }

  rejectAllPending(reason) {
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(new Error(reason));
    }
    this.pending.clear();
  }
}
