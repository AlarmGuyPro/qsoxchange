// Starts the real QSOXchange (a debug build) under tauri-driver, in a throwaway home folder with fixed settings, a
// small park list and a fixed position, so every run starts from the same opening page with the same data.
import { spawn } from "node:child_process";
import { connect } from "node:net";
import { cpSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { remote } from "webdriverio";

const here = resolve(import.meta.dirname);
export const APP = process.env.QSOXCHANGE_APP ?? resolve(here, "../src-tauri/target/debug/qsoxchange");

/** Where the tests are, as the app sees it (Tellico Lake, TN): grid EM75vo. */
export const POSITION = "35.6000,-84.2000";
export const POSITION_GRID = "EM75vo";

export const STATION = {
  callsign: "KQ4WLR",
  operators: "",
  name: "Test Operator",
  email: "test@example.com",
  address: "1 Test St",
  city: "Maryville",
  state: "TN",
  postcode: "37801",
  country: "USA",
  club: "",
  locator: "EM75wn",
};

/** A fresh home folder: settings with the test station (welcome done, no database), and the fixture park list. */
function freshHome() {
  const home = mkdtempSync(join(tmpdir(), "qsox-e2e-"));
  const config = join(home, ".config", "com.qsoxchange.app");
  mkdirSync(join(config, "parks"), { recursive: true });
  cpSync(join(here, "fixtures", "all_parks_ext.csv"), join(config, "parks", "all_parks_ext.csv"));
  writeFileSync(join(config, "parks", "vkff_parks.json"), "[]");
  writeFileSync(join(config, "settings.json"), JSON.stringify({ station: STATION, welcome_done: true, check_updates: false }));
  mkdirSync(join(home, "Documents"), { recursive: true });
  return home;
}

let driver;

/** Start the app from its opening page. `env` adds or overrides test settings (QSOXCHANGE_TEST_POSITION…). */
export async function start(env = {}) {
  const home = freshHome();
  driver = spawn("tauri-driver", ["--port", "4444"], {
    env: {
      ...process.env,
      HOME: home,
      XDG_CONFIG_HOME: join(home, ".config"),
      XDG_DATA_HOME: join(home, ".local", "share"),
      XDG_DOCUMENTS_DIR: join(home, "Documents"),
      QSOXCHANGE_TEST_POSITION: POSITION,
      ...env,
    },
    stdio: ["ignore", "ignore", "inherit"],
  });
  await listening(4444);
  const browser = await remote({
    hostname: "127.0.0.1",
    port: 4444,
    logLevel: process.env.WDIO_LOG ?? "error",
    capabilities: { "tauri:options": { application: APP } },
  });
  return { browser, home };
}

/** Wait until something answers on this port (tauri-driver, started just before), however slow the machine. */
async function listening(port, timeout = 30_000) {
  const until = Date.now() + timeout;
  for (;;) {
    const up = await new Promise((done) => {
      const socket = connect(port, "127.0.0.1", () => {
        socket.end();
        done(true);
      });
      socket.on("error", () => done(false));
    });
    if (up) return;
    if (Date.now() > until) throw new Error(`Nothing answered on port ${port}`);
    await new Promise((r) => setTimeout(r, 100));
  }
}

export async function stop(browser) {
  await browser?.deleteSession().catch(() => {});
  driver?.kill();
  await new Promise((r) => setTimeout(r, 500));
}

/** The element with exactly this text (trimmed), of any kind or of `tag`. */
export function byText(browser, text, tag = "*") {
  return browser.$(`//${tag}[normalize-space(.)=${JSON.stringify(text)}]`);
}

/** Click the first visible element with this text (a menu and a page can both have "New log…"). */
export async function click(browser, text, tag = "button") {
  const xpath = `//${tag}[normalize-space(.)=${JSON.stringify(text)}]`;
  let target;
  await browser.waitUntil(
    async () => {
      for (const el of await browser.$$(xpath)) if (await el.isClickable().catch(() => false)) return (target = el);
      return false;
    },
    { timeout: 10_000, timeoutMsg: `No clickable ${tag} "${text}"` },
  );
  await target.click();
}

/** The page's visible text. */
export async function pageText(browser) {
  return browser.execute(() => document.body.innerText);
}

/** Wait until the page's text matches. */
export async function waitForText(browser, pattern, timeout = 15_000) {
  await browser.waitUntil(async () => pattern.test(await pageText(browser)), {
    timeout,
    timeoutMsg: `Never saw ${pattern} on the page`,
  });
}

/** The input inside the label whose text starts with `label`. */
export function field(browser, label) {
  const lower = "translate(normalize-space(.), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')";
  return browser.$(`//label[starts-with(${lower}, ${JSON.stringify(label.toLowerCase())})]//input`);
}

/** New log's Type of log: Contest, General Logging (DX), At a park (activating) or On a summit (activating). */
export async function pickType(browser, label) {
  const el = await browser.$("//label[starts-with(normalize-space(.), 'Type of log')]//select");
  await el.waitForExist({ timeout: 10_000 });
  await el.selectByVisibleText(label);
}

export async function type(browser, label, text) {
  const el = await field(browser, label);
  await el.waitForExist({ timeout: 10_000 });
  // As a person does it: select what's there and type over it, so the page sees each change.
  await el.click();
  await browser.keys(["Control", "a"]);
  await browser.keys("Backspace");
  if (text) await el.addValue(text);
}

export async function shot(browser, name) {
  mkdirSync(join(here, "screenshots"), { recursive: true });
  await browser.saveScreenshot(join(here, "screenshots", `${name}.png`));
}

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** From the opening page of a fresh start: make the database, and open New log. */
export async function openNewLog(browser) {
  await click(browser, "Create my database");
  await click(browser, "New log…");
  await waitForText(browser, /Type of log/i);
}

/** The value of the input inside the label starting with `label`. */
export async function valueOf(browser, label) {
  return (await field(browser, label)).getValue();
}

/** Type in a box and leave it with Tab, as a person would. */
export async function typeAndTab(browser, label, text) {
  await type(browser, label, text);
  await browser.keys("Tab");
}

const CALL_BOX = "//label[starts-with(normalize-space(.), 'Call')]//input";

/** Create the log the New log form describes, and wait for its logging screen. */
export async function createLog(browser) {
  await click(browser, "Create log…");
  await browser.waitUntil(async () => (await browser.$$(CALL_BOX)).length > 0, {
    timeout: 15_000,
    timeoutMsg: "The logging screen didn't open",
  });
}

/** Log a contact from the entry line: the call, and any other boxes by label (Park, Their summit…). */
export async function logContact(browser, call, boxes = {}) {
  for (const [label, value] of Object.entries(boxes)) await type(browser, label, value);
  const callBox = await browser.$(CALL_BOX);
  await callBox.clearValue();
  await callBox.setValue(call);
  await callBox.click();
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await callBox.getValue()) === "", {
    timeout: 10_000,
    timeoutMsg: `${call} wasn't logged`,
  });
}

/** The log list's rows, each as its cells' text. */
export async function rows(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("table tbody tr")]
      // Without the app's own marks, such as the year's first contact's 🎆.
      .map((tr) => [...tr.querySelectorAll("td")].map((td) => td.innerText.replace(/\p{Extended_Pictographic}|\uFE0F/gu, "").trim()))
      .filter((cells) => cells.length > 3),
  );
}

/** Open a contact's edit window by double-clicking its row. */
export async function editRow(browser, call) {
  // The cell with this call (without marks such as 🎆), tagged so WebDriver can double-click it.
  await browser.waitUntil(
    () =>
      browser.execute((call) => {
        document.querySelector("[data-e2e-row]")?.removeAttribute("data-e2e-row");
        const td = [...document.querySelectorAll("table tbody tr td")].find(
          (td) => td.innerText.replace(/\p{Extended_Pictographic}|\uFE0F/gu, "").trim() === call,
        );
        td?.setAttribute("data-e2e-row", "");
        return !!td;
      }, call),
    { timeout: 10_000, timeoutMsg: `No row for ${call}` },
  );
  await (await browser.$("[data-e2e-row]")).doubleClick();
  await browser.$("//button[normalize-space(.)='Save']").waitForClickable({ timeout: 10_000 });
}

/** Call one of the app's own commands, as its page does (for what has no button a test can press, like a file
 * dialog). */
export async function invoke(browser, command, args = {}) {
  return browser.executeAsync(
    (command, args, done) =>
      window.__TAURI_INTERNALS__
        .invoke(command, args)
        .then((v) => done({ ok: v }))
        .catch((e) => done({ err: String(e) })),
    command,
    args,
  ).then((r) => {
    if ("err" in r) throw new Error(`${command}: ${r.err}`);
    return r.ok;
  });
}

/** The role strip over the logging screen. */
export async function banner(browser) {
  return browser.execute(() => document.querySelector(".banner")?.innerText.replace(/\s+/g, " ").trim() ?? "");
}
