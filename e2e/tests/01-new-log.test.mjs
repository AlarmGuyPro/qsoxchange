// Test plan 1: New log's Type of log and test plan 2: the grid from where you are.
import { test } from "node:test";
import assert from "node:assert/strict";
import { start, stop, click, openNewLog, pageText, waitForText, valueOf, type, POSITION_GRID, shot, pickType, wait } from "../lib.mjs";

test("1. New log asks the type of log, and each one sets up its log", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    const options = await browser.execute(() =>
      [...(document.querySelector("label select")?.options ?? [])].map((o) => o.textContent.trim()),
    );
    assert.deepEqual(options, ["Contest", "General Logging (DX)", "At a park (activating)", "On a summit (activating)"]);

    await pickType(browser, "General Logging (DX)");
    await waitForText(browser, /Hunting parks or chasing summits from home: log them here\. Bring back the park spots with ＋ Park spots/);

    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /For activating a park/);
    assert.match(await pageText(browser), /Your Park \(Or Parks\)/i);

    await pickType(browser, "On a summit (activating)");
    await waitForText(browser, /in W4C\/CM-001, W4C is the Carolinas association, CM its Central Mountains region and 001 the summit/);
    assert.match(await pageText(browser), /Your Summit/i);

    // A contest: the second list is the named contests only.
    await pickType(browser, "Contest");
    const contests = await browser.execute(() =>
      [...(document.querySelectorAll("label select")[1]?.options ?? [])].map((o) => o.value),
    );
    assert.ok(contests.length > 0, "contests listed");
    assert.ok(!contests.includes("general") && !contests.includes("pota") && !contests.includes("sota"), contests.join(" "));
    await shot(browser, "01-new-log");
  } finally {
    await stop(browser);
  }
});

test("1b. Everyday and contest logs keep the home grid from Settings; a field log finds where you are", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "General Logging (DX)");
    await wait(3000);
    assert.equal(await valueOf(browser, "Grid Locator"), "EM75wn");

    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Grid from this computer's location\./);
    assert.equal(await valueOf(browser, "Grid Locator"), POSITION_GRID);

    // Back to an everyday log, and a contest: the home grid again.
    await pickType(browser, "General Logging (DX)");
    await browser.waitUntil(async () => (await valueOf(browser, "Grid Locator")) === "EM75wn", {
      timeout: 5000,
      timeoutMsg: "The everyday log didn't get the home grid back",
    });
    await pickType(browser, "Contest");
    await wait(1000);
    assert.equal(await valueOf(browser, "Grid Locator"), "EM75wn");
  } finally {
    await stop(browser);
  }
});

test("2. The grid comes from where you are, a typed grid is kept, and Locate finds it again", async () => {
  const { browser } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "At a park (activating)");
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
    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Location is turned off for QSOXchange/, 30_000);
    assert.match(await pageText(browser), /This is your home grid, from Settings/);
    assert.equal(await valueOf(browser, "Grid Locator"), "EM75wn");
  } finally {
    await stop(browser);
  }
});
