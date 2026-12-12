import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { DownSubSessionManager, buildDownSubUrl } = require("./downsub_session.js");

describe("ADM DownSub Targeted Capture Session (Ticket 05)", () => {
  it("constructs encoded DownSub URLs cleanly", () => {
    assert.equal(
      buildDownSubUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42"),
      "https://downsub.com/?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ%26t%3D42"
    );
  });

  it("matches .srt/.vtt/.txt downloads from DownSub within 15m TTL and renames using original video title", async () => {
    const backing = {};
    const storage = {
      async get(key) {
        return { [key]: backing[key] };
      },
      async set(obj) {
        Object.assign(backing, obj);
      },
      async remove(key) {
        delete backing[key];
      },
    };
    const mgr = new DownSubSessionManager(storage);
    const t0 = 1_700_000_000_000;

    await mgr.createSession(
      {
        tabId: 42,
        pageUrl: "https://www.youtube.com/watch?v=abc",
        pageTitle: "Deep Dive: Rust Async/Await?",
        saveDir: "/tmp/subs",
      },
      t0
    );

    // Unrelated site .txt download must NOT be hijacked.
    const unrelated = await mgr.matchDownload(
      {
        url: "https://notes.example.com/readme.txt",
        referrer: "https://notes.example.com/",
        filename: "readme.txt",
      },
      t0 + 60_000
    );
    assert.equal(unrelated.matched, false);

    // DownSub .srt download inside 15-minute window MUST match and normalize filename.
    const hit = await mgr.matchDownload(
      {
        url: "https://get.downsub.com/download?id=99&fmt=srt",
        referrer: "https://downsub.com/?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc",
        filename: "[Chinese (Simplified)] random_id.srt",
      },
      t0 + 5 * 60 * 1000
    );
    assert.equal(hit.matched, true);
    assert.equal(hit.filename, "Deep Dive_ Rust Async_Await_.srt");
    assert.equal(hit.saveDir, "/tmp/subs");

    // Non-subtitle file (e.g., .zip) even from DownSub is ignored by targeted subtitle session.
    const nonSub = await mgr.matchDownload(
      {
        url: "https://downsub.com/archive.zip",
        referrer: "https://downsub.com/",
        filename: "archive.zip",
      },
      t0 + 6 * 60 * 1000
    );
    assert.equal(nonSub.matched, false);

    // Session expires strictly after 15 minutes.
    const expired = await mgr.matchDownload(
      {
        url: "https://get.downsub.com/download?id=99&fmt=srt",
        referrer: "https://downsub.com/",
        filename: "late.srt",
      },
      t0 + 15 * 60 * 1000 + 1
    );
    assert.equal(expired.matched, false);
  });
});
