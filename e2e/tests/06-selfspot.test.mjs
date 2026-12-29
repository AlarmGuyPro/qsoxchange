// Spotting yourself as a park log is started, against a stand-in for POTA's server: no real spot is ever posted.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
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
const PROMPT = /Do you want to spot yourself\?/i;

test("online: offered, posts once pressed, then the panel still works", async () => {
  const p = await pota();
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    assert.equal(p.got.posts.length, 0, "nothing posted before Spot");
    await shot(browser, "selfspot-1");
    assert.match(await browser.execute(() => document.activeElement?.closest("label")?.innerText ?? ""), /kHz/, "typing goes to the offer");
    await browser.keys("14285");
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
test("a refusal is shown", async () => {
  const p = await pota(0, 500);
  const { browser } = await start({ QSOXCHANGE_TEST_POTA: p.url });
  try {
    await park(browser);
    await waitForText(browser, PROMPT);
    await type(browser, "kHz", "14285");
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
    assert.match(await browser.execute(() => document.activeElement?.closest("label")?.innerText ?? ""), /kHz/);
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
