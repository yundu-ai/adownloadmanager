// Interprets validated manifest data. Only the extension's isolated world controls local saves.
;((root) => {
  function matches(host, patterns) {
    return patterns?.some((p) => host === p || (p.startsWith("*.") && host.endsWith(p.slice(1))))
  }

  function accepts(pattern, value) {
    try {
      return !!pattern && new RegExp(pattern, "i").test(value)
    } catch {
      return false
    }
  }

  function select(rules, href) {
    const url = new URL(href)
    return rules.filter((r) => r.enabled !== false && matches(url.hostname, r.host_patterns))
      .flatMap((r) => (r.browser_actions || []).map((a) => ({ ...a, pluginId: r.plugin_id })))
      .filter((a) => matches(url.hostname, a.hosts) && accepts(a.path, url.pathname))
  }

  function page(action, href, playing) {
    if (!action?.label) return null
    const url = new URL(href)
    if (action.container) {
      const key = playing?.closest(action.container)?.getAttribute(action.attribute)
      if (!key || !accepts(action.attribute_pattern, key)) return null
      url.pathname = "/" + key
    } else if (action.rewrite) {
      url.pathname = url.pathname.replace(new RegExp(action.path, "i"), action.rewrite)
    }
    return { url: url.href, label: action.label }
  }

  function media(actions, src, playing = false) {
    if (!src || !actions.length) return false
    try {
      const url = new URL(src)
      return /^https?:$/.test(url.protocol) && actions.some((a) =>
        a.media_hosts?.some((h) => h === url.hostname || url.hostname.endsWith("." + h)) &&
        (playing || accepts(a.media_path, url.pathname)))
    } catch {
      return false
    }
  }

  function network(rules, src, initiator) {
    if (!initiator || !/^https?:\/\//.test(initiator)) return false
    const host = new URL(initiator).hostname
    const actions = rules.filter((r) => r.enabled !== false && matches(host, r.host_patterns))
      .flatMap((r) => (r.browser_actions || []).map((a) => ({ ...a, pluginId: r.plugin_id }))).filter((a) => matches(host, a.hosts))
    return actions.find((a) => media([a], src))?.pluginId || false
  }

  function prune(items, rules) {
    if (!items?.size) return false
    const enabled = new Set(rules.filter((r) => r.enabled !== false).map((r) => r.plugin_id))
    let changed = false
    for (const [url, entry] of items) {
      if ((entry.pluginId && !enabled.has(entry.pluginId)) ||
          entry.matchedPluginIds?.some((id) => !enabled.has(id))) {
        items.delete(url)
        changed = true
      }
    }
    return changed
  }

  const api = { select, page, media, network, prune }
  if (typeof module !== "undefined") module.exports = api
  else root.AdmBrowserActions = api
})(globalThis)
