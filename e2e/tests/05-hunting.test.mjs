// Hunting: typing a call that's spotted at a park fills in the park, preferring the spot on your band.
// The spots come from fixtures/pota_spots.json (QSOXCHANGE_TEST_SPOTS), so this runs without the internet.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { start, stop, click, openNewLog, waitForText, pageText, createLog, invoke, rows, shot, wait } from "../lib.mjs";

const SPOTS = resolve(dirname(fileURLToPath(import.meta.url)), "../fixtures/pota_spots.json");
const CALL_BOX = "//label[starts-with(normalize-space(.), 'Call')]//input";

async function typeCall(browser, call) {
  const box = await browser.$(CALL_BOX);
  await box.click();
  await browser.keys(["Control", "a"]);
  await browser.keys("Backspace");
  await box.addValue(call);
}

test("9. Hunting: a spotted call gets its park(s) from the spots, and they're logged with it", async () => {
  const { browser, home } = await start({ QSOXCHANGE_TEST_SPOTS: SPOTS });
  try {
    await openNewLog(browser);
    await click(browser, "At home (hunting, chasing, DX)");
    await createLog(browser);

    // W4EEE is spotted on 20m (the Smokies) and, later, on 40m (Kyker Bottoms): the entry line is on 20m.
    await typeCall(browser, "W4EEE");
    await waitForText(browser, /Park US-0034 · Great Smoky Mountains National Park \(from spots\)/);
    await shot(browser, "09-hunting");
    await browser.keys("Enter");
    await browser.waitUntil(async () => (await (await browser.$(CALL_BOX)).getValue()) === "", { timeout: 10_000 });

    // A two-fer gets both parks.
    await typeCall(browser, "N4CCC");
    await waitForText(browser, /Park US-3949,US-7588/);
    await browser.keys("Enter");
    await browser.waitUntil(async () => (await (await browser.$(CALL_BOX)).getValue()) === "", { timeout: 10_000 });

    // A call that isn't spotted gets no park.
    await typeCall(browser, "AA4DD");
    await wait(1500);
    assert.doesNotMatch(await pageText(browser), /\(from spots\)/);
    await browser.keys("Enter");
    await browser.waitUntil(async () => (await (await browser.$(CALL_BOX)).getValue()) === "", { timeout: 10_000 });

    const r = await rows(browser);
    const row = (call) => r.find((cells) => cells.includes(call))?.join(" ") ?? "";
    assert.match(row("W4EEE"), /\bHunt\b/);
    assert.match(row("N4CCC"), /\bHunt\b/);
    assert.doesNotMatch(row("AA4DD"), /\bHunt\b/);

    const file = join(home, "hunt.adi");
    await invoke(browser, "export_adif", { path: file, from: null, to: null });
    const text = readFileSync(file, "utf8");
    const by = {};
    for (const rec of text.slice(text.toUpperCase().indexOf("<EOH>") + 5).split(/<EOR>/i)) {
      const f = {};
      for (const m of rec.matchAll(/<([A-Z_]+):(\d+)(?::[A-Z])?>/gi)) f[m[1].toUpperCase()] = rec.substr(m.index + m[0].length, Number(m[2]));
      if (f.CALL) by[f.CALL] = f;
    }
    assert.equal(by.W4EEE.POTA_REF, "US-0034");
    assert.equal(by.N4CCC.POTA_REF, "US-3949,US-7588");
    assert.equal(by.AA4DD.POTA_REF, undefined);
  } finally {
    await stop(browser);
  }
});
