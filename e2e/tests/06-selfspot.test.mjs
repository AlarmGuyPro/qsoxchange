// Spotting yourself as a park log is started, against a stand-in for POTA's server: no real spot is ever posted.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { createServer as tcp } from "node:net";
import { start, stop, click, openNewLog, pageText, waitForText, typeAndTab, type, createLog, shot, pickType, wait } from "../lib.mjs";

/** A stand-in for api.pota.app: keeps what's posted. */
async function pota(delay = 0, postStatus = 200) {
  const got = { gets: 0, posts: [] };
  const srv = createServer((q, r) => {
    let b = "";
    q.on("data", (d) => (b += d));
    q.on("end", () => {
      if (q.method === "POST") { got.posts.push({ url: q.url, body: JSON.parse(b) }); r.statusCode = postStatus; return r.end("[]"); }
      got.gets++;
      setTimeout(() => r.end("[]"), delay);
    });
  });
  await new Promise((d) => srv.listen(0, "127.0.0.1", d));
  return { got, url: `http://127.0.0.1:${srv.address().port}`, close: () => srv.closeAllConnections() || srv.close() };
}
async function park(browser, ref = "US-0034") {
  await openNewLog(browser);
  await pickType(browser, "At a park (activating)");
  await wait(1500);
  await typeAndTab(browser, "Your park", ref);
  await createLog(browser);
}
/** A radio behind Hamlib's rigctld: answers what it's on. */
async function radio(on) {
  const srv = tcp((c) => {
    c.on("error", () => {});
    c.on("data", (d) => {
      for (const cmd of d.toString().split("\n").filter(Boolean)) {
        c.write(cmd === "f" ? `${on.hz}\n` : cmd === "m" ? `${on.mode}\n2400\n` : cmd === "t" ? "0\n" : "RPRT 0\n");
        if (cmd.startsWith("F ")) on.hz = Number(cmd.slice(2));
        if (cmd.startsWith("M ")) on.mode = cmd.split(" ")[1];
      }
    });
  });
  await new Promise((d) => srv.listen(0, "127.0.0.1", d));
  return { port: srv.address().port, close: () => srv.close() };
}
/** The window's frequency and mode. */
const says = (browser) =>
  browser.execute(() => {
    const d = document.querySelector("[role=dialog]");
    const i = d.querySelector("label.freq input");
    return { freq: i.value, mode: d.querySelector("select").value, fits: i.scrollWidth <= i.clientWidth };
  });
const PROMPT = /Do you want to spot yourself\?/i;

test("online: offered, posts once pressed, then the panel still works", async () => {
  const p = await pota();
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    assert.equal(p.got.posts.length, 0, "nothing posted before Spot");
    await shot(browser, "selfspot-1");
    assert.match(await browser.execute(() => document.activeElement?.closest("label")?.innerText ?? ""), /MHz/, "typing goes to the offer");
    await browser.keys("14.285");
    await click(browser, "Spot");
    await waitForText(browser, /Spotted on POTA: KQ4WLR at US-0034, 14285\.0 kHz SSB/);
    await shot(browser, "selfspot-2");
    assert.equal(p.got.posts.length, 1);
    assert.equal(p.got.posts[0].url, "/spot/");
    assert.deepEqual(p.got.posts[0].body, { activator: "KQ4WLR", spotter: "KQ4WLR", frequency: "14285.0", reference: "US-0034", mode: "SSB", source: "QSOXchange", comments: "" });
    await click(browser, "Close");
    await wait(500);
    assert.doesNotMatch(await pageText(browser), PROMPT);
    await click(browser, "Spot me");
    await waitForText(browser, /US-0034 to POTA/);
  } finally { await stop(browser); p.close(); }
});
test("the radio fills in the frequency and mode, in MHz, until they're changed by hand; then Spot tunes the radio; and they fit a phone", async () => {
  const p = await pota();
  const on = { hz: 14220000, mode: "USB" };
  const r = await radio(on);
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  const until = (what) => browser.waitUntil(async () => { const s = await says(browser); return s.freq === what.freq && s.mode === what.mode; }, { timeout: 8000, timeoutMsg: `not ${JSON.stringify(what)}` });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    // The radio connects with the window already open.
    await browser.execute(async (port) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const { rig } = await invoke("get_settings");
      await invoke("rig_connect", { config: { ...rig, kind: "rigctld", host: "127.0.0.1", port, poll_ms: 200 } });
    }, r.port);
    await until({ freq: "14.220", mode: "SSB" });
    Object.assign(on, { hz: 7030500, mode: "CW" });
    await until({ freq: "7.0305", mode: "CW" });
    // A phone's width, and its text made larger.
    await browser.execute(() => {
      const f = document.querySelector("[role=dialog] .spotform");
      f.style.width = "250px";
      for (const e of f.querySelectorAll("input, select, label")) e.style.fontSize = "26px";
    });
    assert.ok((await says(browser)).fits, "the whole frequency shows");
    await shot(browser, "selfspot-phone");
    await type(browser, "MHz", "7.200");
    on.hz = 14300000;
    await wait(1000);
    assert.equal((await says(browser)).freq, "7.200", "typed: kept");
    assert.equal(on.hz, 14300000, "not tuned while typing");
    await type(browser, "MHz", "71.200");
    await waitForText(browser, /Not on a band/);
    assert.ok(await browser.execute(() => [...document.querySelectorAll("[role=dialog] button")].find((b) => b.innerText.trim() === "Spot").disabled));
    await type(browser, "MHz", "7.200");
    await browser.execute(() => {
      const m = document.querySelector("[role=dialog] select");
      m.value = "SSB";
      m.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await click(browser, "Spot");
    await browser.waitUntil(() => p.got.posts.length === 1, { timeout: 8000 });
    assert.equal(p.got.posts[0].body.frequency, "7200.0");
    assert.equal(p.got.posts[0].body.mode, "SSB");
    await waitForText(browser, /Radio on 7\.200 MHz, SSB/);
    assert.deepEqual(on, { hz: 7200000, mode: "LSB" });
  } finally { await stop(browser); p.close(); r.close(); }
});
test("a refusal is shown", async () => {
  const p = await pota(0, 500);
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    await type(browser, "MHz", "14.285");
    await click(browser, "Spot");
    await waitForText(browser, /POTA refused the spot/);
    await click(browser, "Not now");
  } finally { await stop(browser); p.close(); }
});
test("offline: not asked", async () => {
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: "http://127.0.0.1:9" });
  try { await park(browser); await waitForText(browser, /POTA can't be reached just now/); assert.doesNotMatch(await pageText(browser), PROMPT); } finally { await stop(browser); }
});
test("already typing a call when the answer comes: a line, no window", async () => {
  const p = await pota(5000);
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await browser.$("//label[starts-with(normalize-space(.), 'Call')]//input").setValue("W4AAA");
    await waitForText(browser, /You're online: Spot me/);
    assert.doesNotMatch(await pageText(browser), PROMPT);
  } finally { await stop(browser); p.close(); }
});
test("a second park log, with a call left typed in the one before: still asked, with the cursor in the window", async () => {
  const p = await pota(700);
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    await click(browser, "Not now");
    await browser.$("//label[starts-with(normalize-space(.), 'Call')]//input").setValue("W4AAA");
    await browser.execute(() => [...document.querySelectorAll("button")].find((b) => /^Log\b/.test(b.innerText.trim())).click());
    await wait(400);
    await browser.execute(() => [...document.querySelectorAll("[role=menuitem]")].find((b) => /^New log/.test(b.innerText.trim())).click());
    await waitForText(browser, /Type of log/i);
    await pickType(browser, "At a park (activating)");
    await wait(1500);
    await typeAndTab(browser, "Your park", "US-3949");
    await createLog(browser);
    await waitForText(browser, PROMPT);
    await wait(300);
    assert.match(await browser.execute(() => document.activeElement?.closest("label")?.innerText ?? ""), /MHz/);
  } finally { await stop(browser); p.close(); }
});
test("everyday log and summit log: not asked, not checked", async () => {
  const p = await pota();
  for (const kind of ["General Logging (DX)", "On a summit (activating)"]) {
    const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
    try {
      await openNewLog(browser);
      await pickType(browser, kind);
      if (kind.startsWith("On")) await typeAndTab(browser, "Your summit", "W4C/CM-001");
      await createLog(browser); await wait(2500);
      assert.doesNotMatch(await pageText(browser), PROMPT);
    } finally { await stop(browser); }
  }
  assert.equal(p.got.gets, 0);
  p.close();
});
