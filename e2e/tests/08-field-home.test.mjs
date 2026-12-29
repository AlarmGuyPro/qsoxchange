// The field view's opening screen, at a phone's size: its four choices, and the radio's connection.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:net";
import { invoke, pageText, shot, start, stop, waitForText } from "../lib.mjs";

const tap = async (b, re) => {
  const done = await b.execute((s) => {
    const x = [...document.querySelectorAll("button")].find((e) => new RegExp(s).test(e.getAttribute("aria-label") ?? "") || new RegExp(s).test(e.innerText.trim()));
    const ready = !!x && !x.disabled;
    x?.click();
    return ready;
  }, re);
  assert.ok(done, `No button ${re} to press`);
};

/** Open the field view, at a phone's size, on its opening screen. */
async function phone(b) {
  await b.execute(() => localStorage.setItem("qsoxchange.field", "1"));
  await b.setWindowSize(420, 760);
  await b.refresh();
  await waitForText(b, /Everyday log/);
}

/** A pretend rigctld on `port`, on 14.062 MHz CW. */
async function radio(port = 0) {
  const sockets = new Set();
  const server = createServer((s) => {
    sockets.add(s);
    s.on("error", () => {});
    s.on("data", (d) => {
      for (const line of d.toString().split("\n").filter(Boolean)) {
        const c = line.replace(/^\+?\\?/, "")[0];
        s.write(c === "f" ? "14062000\n" : c === "m" ? "CW\n500\n" : c === "t" ? "0\n" : "RPRT 0\n");
      }
    });
  });
  await new Promise((r) => server.listen(port, "127.0.0.1", r));
  return { port: server.address().port, stop: () => (sockets.forEach((s) => s.destroy()), new Promise((r) => server.close(r))) };
}

test("The four choices lead where they say, and back", async () => {
  const { browser: b } = await start();
  try {
    await phone(b);
    const text = await pageText(b);
    for (const t of [/Start an activation/, /Open a log/, /Pair with your main logger/, /Connect a radio/]) assert.match(text, t);
    await shot(b, "08-opening-screen");

    await tap(b, "^Start an activation");
    await waitForText(b, /US-7622/);
    await tap(b, "^Back$");
    await waitForText(b, /Everyday log/);

    await tap(b, "^Pair with");
    await waitForText(b, /Find my main logger/);
    await tap(b, "^Cancel$");

    await tap(b, "^Connect a radio");
    await waitForText(b, /Connect via/);
    await tap(b, "^Cancel$");

    await tap(b, "^Open a log");
    await waitForText(b, /Your logs/i);
  } finally {
    await stop(b);
  }
});

test("The radio's connection: on, lost with why, and back", async () => {
  const { browser: b } = await start();
  let rig = await radio();
  try {
    const settings = await invoke(b, "get_settings");
    const config = { ...settings.rig, kind: "rigctld", host: "127.0.0.1", port: rig.port };
    await invoke(b, "rig_connect", { config });
    await phone(b);
    await waitForText(b, /14[ ,.]?062.*CW/);
    await shot(b, "08-radio-connected");

    const port = rig.port;
    await rig.stop();
    await waitForText(b, /Not connected:/);
    await shot(b, "08-radio-lost");

    rig = await radio(port);
    await b.execute(() => [...document.querySelectorAll(".radio button")].find((e) => e.innerText === "Connect")?.click());
    await waitForText(b, /14[ ,.]?062.*CW/);
    assert.doesNotMatch(await pageText(b), /Not connected/);
  } finally {
    await rig.stop();
    await stop(b);
  }
});

test("An everyday log is made once, then opened again", async () => {
  const { browser: b } = await start();
  try {
    // A new phone: no call or grid yet, so they're asked for.
    const settings = await invoke(b, "get_settings");
    await invoke(b, "save_settings", { settings: { ...settings, station: { ...settings.station, callsign: "", locator: "" } } });
    await phone(b);
    await tap(b, "^Everyday log");
    await waitForText(b, /Start logging/);
    await b.waitUntil(async () => (await b.$('input[placeholder="QF56od"]').getValue()) === "EM75vo", { timeout: 10000 });
    await tap(b, "^Start logging");
    await waitForText(b, /Enter your callsign/);
    await b.$('input[placeholder="VK2ABC"]').setValue("kq4wlr");
    await shot(b, "08-everyday");
    await tap(b, "^Start logging");
    await b.waitUntil(async () => !(await b.$(".home").isExisting()), { timeout: 10000 });
    const logs = (await invoke(b, "database_status")).logs;
    assert.deepEqual(logs.map((l) => [l.contest_id, l.station]), [["general", "KQ4WLR"]]);

    // Opened again with a log: the log itself, not the opening screen.
    await b.refresh();
    await waitForText(b, /General logging/);
    assert.equal(await b.$(".home").isExisting(), false);
  } finally {
    await stop(b);
  }
});
