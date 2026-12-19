// Test plan 3: parks near you and park checking; test plan 4: a park activation log's strip and Role column.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  start,
  stop,
  click,
  openNewLog,
  pageText,
  waitForText,
  valueOf,
  type,
  typeAndTab,
  createLog,
  logContact,
  rows,
  banner,
  shot,
  pickType,
} from "../lib.mjs";

test("3. A new park log offers the parks near you, names a typed park, and flags a wrong or far one", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Parks near you:/);
    const text = await pageText(browser);
    // Closest first, within 25 km: the fixture's four Tennessee parks, not the Smokies (68 km) or Great Sand Dunes.
    const near = text.split("Parks near you:")[1];
    const order = ["US-7622", "US-3949", "US-2946", "US-7588"].map((r) => near.indexOf(`${r} `));
    assert.ok(order.every((i) => i >= 0), `all four offered: ${near.slice(0, 300)}`);
    assert.ok(order.every((i, n) => n === 0 || i > order[n - 1]), "closest first");
    assert.ok(!near.slice(0, order[3] + 60).includes("US-0034"), "the Smokies aren't offered");

    // The nearest (3.8 km) goes in the box, to check.
    assert.equal(await valueOf(browser, "Your park"), "US-7622");
    assert.match(text, /The park nearest you, from the park list: check it's the one you're in\./);

    // Typing over it clears that note, names the park, and (68 km away) asks for a second look.
    await typeAndTab(browser, "Your park", "us0034");
    await waitForText(browser, /Great Smoky Mountains National Park/);
    await waitForText(browser, /US-0034's listed position is 68 km from where you are/);
    assert.doesNotMatch(await pageText(browser), /The park nearest you/);

    // A park that isn't in the list.
    await typeAndTab(browser, "Your park", "US-99999");
    await waitForText(browser, /US-99999 isn't in the park list: check the number\./);

    // Picking a nearby park from the buttons adds it.
    await type(browser, "Your park", "");
    await click(browser, "US-3949 · 5 km · Kyker Bottoms Wildlife Refuge");
    assert.equal(await valueOf(browser, "Your park"), "US-3949");
    await shot(browser, "03-parks");
  } finally {
    await stop(browser);
  }
});

test("4. A park log shows Activating with today's count, and tags each contact's role", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Parks near you:/);
    await typeAndTab(browser, "Your park", "US-0034");
    await createLog(browser);
    await browser.waitUntil(
      async () => /ACTIVATING US-0034 Great Smoky Mountains National Park 0 of 10 today/i.test(await banner(browser)),
      { timeout: 10_000, timeoutMsg: "The strip didn't show the park and 0 of 10" },
    );

    await logContact(browser, "W4AAA");
    await logContact(browser, "K4BBB");
    await logContact(browser, "N4CCC", { Park: "US-0033" });
    assert.match(await banner(browser), /3 of 10 today/);

    const r = await rows(browser);
    const row = (call) => r.find((cells) => cells.includes(call))?.join(" ") ?? "";
    assert.match(row("W4AAA"), /\bActivation\b/);
    assert.match(row("N4CCC"), /\bP2P\b/);

    // A dupe doesn't count.
    await logContact(browser, "W4AAA");
    assert.match(await banner(browser), /3 of 10 today/);

    for (const call of ["W4EEE", "W4FFF", "W4GGG", "W4HHH", "W4III", "W4JJJ", "W4KKK"]) await logContact(browser, call);
    assert.match(await banner(browser), /10 of 10 today · activated/);
    await shot(browser, "04-park-log");
  } finally {
    await stop(browser);
  }
});
