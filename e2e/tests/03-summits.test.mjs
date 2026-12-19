// Test plan 5: a summit activation log; test plan 6: hunting and chasing in an everyday log.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  start,
  stop,
  click,
  openNewLog,
  pageText,
  waitForText,
  type,
  createLog,
  logContact,
  rows,
  banner,
  shot,
  field,
  editRow,
  valueOf,
  pickType,
} from "../lib.mjs";

test("5. A summit log tidies the summit, counts four stations, and tags S2S", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "On a summit (activating)");
    await type(browser, "Your summit", "w4c/cm001");
    await createLog(browser);
    await browser.waitUntil(async () => /ACTIVATING W4C\/CM-001 0 of 4 today/i.test(await banner(browser)), {
      timeout: 10_000,
      timeoutMsg: "The strip didn't show W4C/CM-001 and 0 of 4",
    });
    // Your summit, read-only, then theirs.
    assert.equal(await (await field(browser, "My summit")).getValue(), "W4C/CM-001");
    assert.ok(await (await field(browser, "Their summit")).isExisting());

    await logContact(browser, "W4AAA");
    assert.match(await banner(browser), /1 of 4 today/);
    await logContact(browser, "K4BBB", { "Their summit": "w4g/ng001" });
    await logContact(browser, "N4CCC", { "Their summit": "Mt Mitchell" });
    await logContact(browser, "W4EEE");
    await logContact(browser, "W4EEE/P", {});
    const r = await rows(browser);
    const row = (call) => r.find((cells) => cells.includes(call))?.join(" ") ?? "";
    assert.match(row("W4AAA"), /\bActivation\b/);
    assert.match(row("K4BBB"), /W4G\/NG-001.*\bS2S\b/);
    // A summit that isn't one: logged, and flagged in the Role column.
    assert.match(row("N4CCC"), /\bCheck\b/);
    // W4EEE and W4EEE/P are one station: four in all.
    assert.match(await banner(browser), /4 of 4 today · activated/);
    // The same station again on the band and mode: a dupe.
    await logContact(browser, "W4AAA");
    assert.equal((await rows(browser)).filter((c) => c.includes("W4AAA") && c.join(" ").includes("Dupe")).length, 1);
    assert.match(await banner(browser), /4 of 4 today · activated/);
    await waitForText(browser, /Activated at \d\d:\d\d UTC/);
    assert.match(await pageText(browser), /1 summit to summit/);
    assert.doesNotMatch(await pageText(browser), /PARK SPOTS/i);
    await shot(browser, "05-summit-log");
  } finally {
    await stop(browser);
  }
});

const headers = (browser) =>
  browser.execute(() => [...document.querySelectorAll("table thead th")].map((th) => th.innerText.trim().toUpperCase()));

test("6. An everyday log has no strip, and shows Role only once a contact has a park or summit", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "General Logging (DX)");
    await createLog(browser);
    await logContact(browser, "W4AAA");
    await logContact(browser, "K4BBB");
    await logContact(browser, "N4CCC");
    // Ordinary DX contacts: no strip, and no Role column taking room.
    assert.equal(await banner(browser), "");
    assert.ok(!(await headers(browser)).some((h) => h.startsWith("ROLE")), (await headers(browser)).join(" "));

    await editRow(browser, "W4AAA");
    await type(browser, "Park", "US-0034");
    await click(browser, "Save");
    await editRow(browser, "K4BBB");
    await type(browser, "Summit", "w4c/cm001");
    await click(browser, "Save");
    await browser.waitUntil(async () => /\bChase\b/.test((await rows(browser)).flat().join(" ")), { timeout: 10_000 });
    assert.ok((await headers(browser)).some((h) => h.startsWith("ROLE")), "Role column once there's a park or summit");
    let r = await rows(browser);
    const row = (call) => r.find((cells) => cells.includes(call))?.join(" ") ?? "";
    assert.match(row("W4AAA"), /\bHunt\b/);
    assert.match(row("K4BBB"), /\bChase\b/);
    assert.doesNotMatch(row("N4CCC"), /\b(Hunt|Chase)\b/);

    // The summit is kept as typed, tidied.
    await editRow(browser, "K4BBB");
    assert.equal(await valueOf(browser, "Summit"), "W4C/CM-001");
    // Not a summit: refused, and nothing changes.
    await type(browser, "Summit", "Mt Mitchell");
    await click(browser, "Save");
    await waitForText(browser, /Summit: type a summit reference such as W4C\/CM-001/);
    await click(browser, "Cancel");
    r = await rows(browser);
    assert.match(row("K4BBB"), /\bChase\b/);
    await shot(browser, "06-everyday-log");
  } finally {
    await stop(browser);
  }
});
