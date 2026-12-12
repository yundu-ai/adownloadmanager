// Browser proxy configuration reader & proxy_override formatter (Chromium & Firefox MV3).
// Pure helpers are unit-tested in Node; browser adapter gracefully falls back to null when unavailable.
(function (root) {
  function globToRegExp(pattern) {
    const escaped = String(pattern || "").replace(/[.+^${}()|[\]\\]/g, "\\$&");
    return new RegExp("^" + escaped.replace(/\*/g, ".*").replace(/\?/g, ".") + "$", "i");
  }

  function isLocalHost(host) {
    const h = String(host || "").trim().toLowerCase().replace(/^\[|\]$/g, "");
    if (!h) return false;
    if (h === "localhost" || h === "127.0.0.1" || h === "::1") return true;
    return !h.includes(".") && !h.includes(":");
  }

  function parseHostAndPort(raw) {
    const s = String(raw || "").trim();
    if (!s) return { host: "", port: "" };
    const bracketMatch = /^\[([^\]]+)\](?::(\d+))?$/.exec(s);
    if (bracketMatch) {
      return { host: bracketMatch[1].toLowerCase(), port: bracketMatch[2] || "" };
    }
    const idx = s.lastIndexOf(":");
    if (idx > 0 && !s.slice(0, idx).includes(":")) {
      return { host: s.slice(0, idx).toLowerCase(), port: s.slice(idx + 1) };
    }
    return { host: s.toLowerCase(), port: "" };
  }

  function matchesBypassRule(parsedUrl, rawRule) {
    let rule = String(rawRule || "").trim();
    if (!rule) return false;
    if (rule === "*") return true;
    if (rule.toLowerCase() === "<local>") {
      return isLocalHost(parsedUrl.hostname);
    }

    const host = parsedUrl.hostname.toLowerCase().replace(/\.$/, "");
    const scheme = parsedUrl.protocol.replace(/:$/, "").toLowerCase();
    const port = parsedUrl.port || "";

    // Optional scheme prefix (e.g. "https://*.example.com")
    const schemeSep = rule.indexOf("://");
    if (schemeSep > 0) {
      const ruleScheme = rule.slice(0, schemeSep).toLowerCase();
      if (ruleScheme !== "*" && ruleScheme !== scheme) return false;
      rule = rule.slice(schemeSep + 3);
    }
    // Strip any trailing path
    const slashIdx = rule.indexOf("/");
    if (slashIdx >= 0) rule = rule.slice(0, slashIdx);

    const { host: ruleHostRaw, port: rulePort } = parseHostAndPort(rule);
    const ruleHost = ruleHostRaw.replace(/\.$/, "");
    if (!ruleHost) return false;
    if (rulePort && rulePort !== "*" && port && rulePort !== port) return false;

    if (ruleHost.startsWith(".")) {
      const suffix = ruleHost.slice(1);
      return !!suffix && (host === suffix || host.endsWith("." + suffix));
    }
    if (ruleHost.startsWith("*.")) {
      const suffix = ruleHost.slice(2);
      return !!suffix && host.length > suffix.length && host.endsWith("." + suffix);
    }
    if (ruleHost.includes("*") || ruleHost.includes("?")) {
      return globToRegExp(ruleHost).test(host);
    }
    return host === ruleHost;
  }

  function isBypassedByProxyList(targetUrl, bypassList) {
    if (!targetUrl || !Array.isArray(bypassList) || bypassList.length === 0) return false;
    let parsed;
    try {
      parsed = new URL(targetUrl);
    } catch {
      return false;
    }
    for (const rule of bypassList) {
      if (matchesBypassRule(parsed, rule)) return true;
    }
    return false;
  }

  function normalizeScheme(rawScheme, fallback = "http") {
    const s = String(rawScheme || fallback).trim().toLowerCase();
    if (s === "https") return "https";
    if (s === "socks" || s === "socks5" || s === "socks5h") return "socks5h";
    if (s === "socks4") return "socks4";
    if (s === "quic") return "https";
    return "http";
  }

  function formatProxyServer(server, fallbackScheme = "http") {
    if (!server) return null;
    if (typeof server === "string") {
      const trimmed = server.trim();
      if (!trimmed) return null;
      if (trimmed.includes("://")) return trimmed;
      const scheme = normalizeScheme(fallbackScheme, "http");
      return `${scheme}://${trimmed}`;
    }
    const host = String(server.host || "").trim();
    if (!host) return null;
    const scheme = normalizeScheme(server.scheme, fallbackScheme);
    const port = server.port != null && String(server.port).trim() !== "" ? String(server.port).trim() : "";
    const formattedHost = host.includes(":") && !host.startsWith("[") ? `[${host}]` : host;
    return port ? `${scheme}://${formattedHost}:${port}` : `${scheme}://${formattedHost}`;
  }

  function formatChromiumProxyConfig(cfg, targetUrl) {
    const mode = String(cfg.mode || "").toLowerCase();
    if (mode === "direct") return "direct";
    if (mode === "system" || mode === "auto_detect" || !mode) return null;

    if (mode === "pac_script") {
      const pacUrl = String(cfg.pacScript?.url || "").trim();
      if (pacUrl) return `pac:${pacUrl}`;
      const pacData = String(cfg.pacScript?.data || "").trim();
      if (pacData) return `pac_data:${pacData}`;
      return null;
    }

    if (mode === "fixed_servers") {
      const rules = cfg.rules || {};
      if (isBypassedByProxyList(targetUrl, rules.bypassList)) {
        return "direct";
      }
      let scheme = "http";
      try {
        scheme = new URL(targetUrl).protocol.replace(/:$/, "").toLowerCase();
      } catch {}
      let chosen = null;
      if (scheme === "https") {
        chosen = rules.proxyForHttps || rules.singleProxy || rules.fallbackProxy;
      } else if (scheme === "http") {
        chosen = rules.proxyForHttp || rules.singleProxy || rules.fallbackProxy;
      } else if (scheme === "ftp" || scheme === "ftps") {
        chosen = rules.proxyForFtp || rules.singleProxy || rules.fallbackProxy;
      } else {
        chosen = rules.singleProxy || rules.fallbackProxy;
      }
      return formatProxyServer(chosen, "http");
    }

    return null;
  }

  function formatFirefoxProxyConfig(cfg, targetUrl) {
    const ptype = String(cfg.proxyType || "").toLowerCase();
    if (ptype === "none") return "direct";
    if (ptype === "system" || ptype === "autodetect" || !ptype) return null;

    if (ptype === "autoconfig") {
      const pacUrl = String(cfg.autoConfigUrl || "").trim();
      return pacUrl ? `pac:${pacUrl}` : null;
    }

    if (ptype === "manual") {
      const bypassList = String(cfg.passthrough || "")
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      if (isBypassedByProxyList(targetUrl, bypassList)) {
        return "direct";
      }
      let scheme = "http";
      try {
        scheme = new URL(targetUrl).protocol.replace(/:$/, "").toLowerCase();
      } catch {}
      const socksScheme = Number(cfg.socksVersion) === 4 ? "socks4" : "socks5h";
      if (scheme === "https" && cfg.ssl) return formatProxyServer(cfg.ssl, "http");
      if (scheme === "http" && cfg.http) return formatProxyServer(cfg.http, "http");
      if ((scheme === "ftp" || scheme === "ftps") && cfg.ftp) return formatProxyServer(cfg.ftp, "http");
      if (cfg.httpAll && cfg.http) return formatProxyServer(cfg.http, "http");
      if (cfg.socks) return formatProxyServer(cfg.socks, socksScheme);
      if (cfg.ssl) return formatProxyServer(cfg.ssl, "http");
      if (cfg.http) return formatProxyServer(cfg.http, "http");
      return null;
    }

    return null;
  }

  /**
   * Convert a browser `proxy.settings` value object (Chromium or Firefox) into a canonical
   * `proxy_override` string for `adm-daemon` (or `null` when daemon should use system proxy).
   */
  function formatProxyOverride(configValue, targetUrl) {
    if (!configValue || typeof configValue !== "object") return null;
    if (typeof configValue.mode === "string") {
      return formatChromiumProxyConfig(configValue, targetUrl);
    }
    if (typeof configValue.proxyType === "string") {
      return formatFirefoxProxyConfig(configValue, targetUrl);
    }
    return null;
  }

  function readProxySettings(proxyApi) {
    return new Promise((resolve) => {
      if (!proxyApi?.settings?.get) {
        resolve(null);
        return;
      }
      let settled = false;
      const done = (val) => {
        if (settled) return;
        settled = true;
        resolve(val || null);
      };
      try {
        const ret = proxyApi.settings.get({}, (details) => {
          if (typeof chrome !== "undefined" && chrome?.runtime?.lastError) {
            done(null);
            return;
          }
          done(details?.value ?? null);
        });
        if (ret && typeof ret.then === "function") {
          ret.then((details) => done(details?.value ?? null)).catch(() => done(null));
        }
      } catch {
        done(null);
      }
    });
  }

  /**
   * Read the active browser proxy configuration for `targetUrl`.
   * Gracefully returns `null` if the `proxy` permission or API is unavailable.
   */
  async function detectProxyOverrideForUrl(targetUrl, proxyApiOverride) {
    try {
      const api =
        proxyApiOverride !== undefined
          ? proxyApiOverride
          : (typeof chrome !== "undefined" && chrome?.proxy) ||
            (typeof browser !== "undefined" && browser?.proxy) ||
            null;
      if (!api) return null;
      const cfg = await readProxySettings(api);
      return formatProxyOverride(cfg, targetUrl);
    } catch {
      return null;
    }
  }

  const api = {
    isBypassedByProxyList,
    formatProxyOverride,
    detectProxyOverrideForUrl,
  };

  root.AdmProxy = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : self);
