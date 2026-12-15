// Test plan 1: "Where are you operating from?" and test plan 2: the grid from where you are.
import { test } from "node:test";
import assert from "node:assert/strict";
import { start, stop, click, openNewLog, pageText, waitForText, valueOf, type, POSITION_GRID, shot } from "../lib.mjs";

test("1. New log asks where you're operating from, and each answer sets up its log", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    const text = await pageText(browser);
    for (const b of ["At a park (activating)", "On a summit (activating)", "At home (hunting, chasing, DX)", "A contest"])
      assert.ok(text.includes(b), `button ${b}`);

    await click(browser, "At home (hunting, chasing, DX)");
    await waitForText(browser, /Hunting parks or chasing summits from home: log them here/);

    await click(browser, "At a park (activating)");
    await waitForText(browser, /For activating a park/);
    assert.match(await pageText(browser), /Your Park \(Or Parks\)/i);

    await click(browser, "On a summit (activating)");
    await waitForText(browser, /in W4C\/CM-001, W4C is the Carolinas association, CM its Central Mountains region and 001 the summit/);
    assert.match(await pageText(browser), /Your Summit/i);

    await click(browser, "A contest");
    await waitForText(browser, /Log Type/i);
    await shot(browser, "01-new-log");
  } finally {
    await stop(browser);
  }
});

test("2. The grid comes from where you are, a typed grid is kept, and Locate finds it again", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await click(browser, "At a park (activating)");
    await waitForText(browser, /Grid from this computer's location\./);
    assert.equal(await valueOf(browser, "Grid Locator"), POSITION_GRID);

    await type(browser, "Grid Locator", "EM75ab");
    await browser.waitUntil(async () => !/Grid from this computer's location/.test(await pageText(browser)), { timeout: 5000 });
    assert.equal(await valueOf(browser, "Grid Locator"), "EM75ab");

    await click(browser, "Locate");
    await waitForText(browser, /Grid from this computer's location\./);
    assert.equal(await valueOf(browser, "Grid Locator"), POSITION_GRID);
  } finally {
    await stop(browser);
  }
});

test("2b. With location turned off, it says so and where to turn it on", async () => {
  const { browser } = await start({ QSOXCHANGE_TEST_POSITION: "denied" });
  try {
    await openNewLog(browser);
    await click(browser, "At a park (activating)");
    await waitForText(browser, /Location is turned off for QSOXchange/, 30_000);
    assert.match(await pageText(browser), /This is your home grid, from Settings/);
    assert.equal(await valueOf(browser, "Grid Locator"), "EM75wn");
  } finally {
    await stop(browser);
  }
});
