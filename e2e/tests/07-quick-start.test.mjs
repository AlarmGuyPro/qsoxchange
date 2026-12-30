// The field view's quick start, at a phone's size: Start says what's missing, and Settings is there before any log.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pageText, start, stop, wait, waitForText } from "../lib.mjs";

const tap = (b, re) =>
  b.execute((s) => {
    const x = [...document.querySelectorAll("button")].find((e) => new RegExp(s).test(e.getAttribute("aria-label") ?? "") || new RegExp(s).test(e.innerText.trim()));
    x?.click();
    return !!x && !x.disabled;
  }, re);
/** What the footer says, and whether it's on the screen. */
const said = (b) =>
  b.execute(() => {
    const e = document.querySelector("[role=alert]");
    const r = e?.getBoundingClientRect();
    return { text: e?.innerText ?? "", seen: !!r && r.top >= 0 && r.bottom <= innerHeight, box: document.activeElement?.placeholder ?? "" };
  });
const setCall = (b, v) =>
  b.execute((v) => {
    const i = document.querySelector('input[placeholder="VK2ABC"]');
    i.value = v;
    i.dispatchEvent(new Event("input", { bubbles: true }));
  }, v);

test("Start says what's missing, Settings opens with no log, then the log starts", async () => {
  const { browser: b } = await start();
  try {
    await b.execute(() => localStorage.setItem("qsoxchange.field", "1"));
    await b.setWindowSize(420, 760);
    await b.refresh();
    await waitForText(b, /Everyday log/);
    assert.ok(await tap(b, "^Start an activation"));
    await waitForText(b, /US-7622/);
    assert.ok(await tap(b, "^Start$"), "Start can be pressed");
    await wait(300);
    let s = await said(b);
    assert.match(s.text, /Choose the park/);
    assert.ok(s.seen);
    assert.match(s.box, /AU-1961/);

    assert.ok(await tap(b, "^Settings$"));
    await waitForText(b, /Other devices/);
    assert.ok(await tap(b, "^Other devices"));
    await waitForText(b, /Find my main logger/);
    await wait(500);
    assert.doesNotMatch(await pageText(b), /Open your database first/);
    assert.ok(await tap(b, "^(Cancel|Close)$"));
    await waitForText(b, /Start an activation/);

    await setCall(b, "");
    await tap(b, "US-7622");
    await wait(500);
    await tap(b, "^Start at");
    await wait(300);
    s = await said(b);
    assert.match(s.text, /Enter your callsign/);
    assert.ok(s.seen);

    await setCall(b, "KQ4WLR");
    await tap(b, "^Start at");
    await b.waitUntil(async () => !(await b.$(".quick").isExisting()), { timeout: 10000 });
    await waitForText(b, /US-7622/);
  } finally {
    await stop(b);
  }
});
