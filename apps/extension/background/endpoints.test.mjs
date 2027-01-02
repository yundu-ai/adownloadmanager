import assert from "node:assert/strict"
import { describe, it } from "node:test"

import AdmEndpoints from "./endpoints.js"

describe("ADM Multi-Endpoint Configuration", () => {
  it("parses ws URL, adm:// URI, and JSON credentials", () => {
    assert.deepEqual(
      AdmEndpoints.parseEndpointCredential("ws://127.0.0.1:19877/?token=tok_123&name=Portable"),
      { wsUrl: "ws://127.0.0.1:19877", authToken: "tok_123", name: "Portable" },
    )
    assert.deepEqual(
      AdmEndpoints.parseEndpointCredential("adm://connect?ws=ws%3A%2F%2F127.0.0.1%3A17890&token=abc&name=Dev"),
      { wsUrl: "ws://127.0.0.1:17890", authToken: "abc", name: "Dev" },
    )
    assert.deepEqual(
      AdmEndpoints.parseEndpointCredential('{"wsUrl":"wss://127.0.0.1:18000/","token":"sec","name":"TLS"}'),
      { wsUrl: "wss://127.0.0.1:18000", authToken: "sec", name: "TLS" },
    )
    assert.equal(AdmEndpoints.parseEndpointCredential("http://127.0.0.1:17890/?token=bad"), null)
    assert.equal(AdmEndpoints.parseEndpointCredential("ws://127.0.0.1:17890"), null)
  })

  it("supports upsert, edit preserving token, selection, delete fallback, and redacted snapshots", () => {
    let cfg = AdmEndpoints.createDefaultEndpointsConfig()
    const added = AdmEndpoints.upsertEndpointProfile(cfg, {
      name: "Portable ADM",
      wsUrl: "ws://127.0.0.1:19877/",
      authToken: "secret-1",
    })
    assert.equal(added.ok, true)
    cfg = added.config
    assert.equal(cfg.mode, "custom")
    assert.equal(cfg.activeId, added.profile.id)

    // Edit name/url with blank token keeps existing token.
    const edited = AdmEndpoints.upsertEndpointProfile(cfg, {
      id: added.profile.id,
      name: "Portable ADM 2",
      wsUrl: "ws://127.0.0.1:19878",
      authToken: "",
    })
    assert.equal(edited.ok, true)
    cfg = edited.config
    assert.equal(AdmEndpoints.getActiveCustomProfile(cfg).authToken, "secret-1")

    const pub = AdmEndpoints.toPublicEndpointsSnapshot(cfg)
    assert.equal(pub.profiles[0].hasToken, true)
    assert.equal("authToken" in pub.profiles[0], false)

    cfg = AdmEndpoints.selectEndpointTarget(cfg, { mode: "auto", activeId: null })
    assert.equal(cfg.mode, "auto")
    assert.equal(AdmEndpoints.getActiveCustomProfile(cfg), null)

    cfg = AdmEndpoints.selectEndpointTarget(cfg, { mode: "custom", activeId: added.profile.id })
    assert.equal(cfg.mode, "custom")

    cfg = AdmEndpoints.deleteEndpointProfile(cfg, added.profile.id)
    assert.equal(cfg.mode, "auto")
    assert.equal(cfg.profiles.length, 0)
  })
})
