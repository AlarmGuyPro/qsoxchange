// Test plan 7 and 8: ADIF export and import of the summit and park fields; and a plugged-in GPS for the grid.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync, existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import {
  start,
  stop,
  click,
  openNewLog,
  waitForText,
  valueOf,
  type,
  typeAndTab,
  createLog,
  logContact,
  invoke,
  wait,
  pickType,
} from "../lib.mjs";

/** The ADIF records in a file, each as a map of field to value. */
function records(text) {
  const body = text.slice(text.toUpperCase().indexOf("<EOH>") + 5);
  return body
    .split(/<EOR>/i)
    .map((r) => {
      const out = {};
      for (const m of r.matchAll(/<([A-Z_]+):(\d+)(?::[A-Z])?>/gi)) {
        const at = m.index + m[0].length;
        out[m[1].toUpperCase()] = r.slice(at, at + Number(m[2]));
      }
      return out;
    })
    .filter((r) => r.CALL);
}

test("7–8. A summit log's ADIF has MY_SOTA_REF and SOTA_REF, and imports back the same", async () => {
  const { browser, home } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "On a summit (activating)");
    await type(browser, "Your summit", "W4C/CM-001");
    await createLog(browser);
    await logContact(browser, "W4AAA");
    await logContact(browser, "K4BBB", { "Their summit": "W4G/NG-001" });

    const file = join(home, "summit.adi");
    assert.equal(await invoke(browser, "export_adif", { path: file, from: null, to: null }), 2);
    const recs = records(readFileSync(file, "utf8"));
    const by = Object.fromEntries(recs.map((r) => [r.CALL, r]));
    assert.equal(by.W4AAA.MY_SOTA_REF, "W4C/CM-001");
    assert.equal(by.W4AAA.SOTA_REF, undefined);
    assert.equal(by.K4BBB.MY_SOTA_REF, "W4C/CM-001");
    assert.equal(by.K4BBB.SOTA_REF, "W4G/NG-001");

    // Into a new summit log: the summits come back.
    await click(browser, "Log ▾");
    await click(browser, "New log…");
    await waitForText(browser, /Type of log/i);
    await pickType(browser, "On a summit (activating)");
    await type(browser, "Your summit", "W4C/CM-001");
    await createLog(browser);
    await invoke(browser, "import_adif", { path: file, from: null, to: null });
    const view = await invoke(browser, "get_log");
    const qsos = typeof view.qsos === "string" ? JSON.parse(view.qsos) : view.qsos;
    const k = qsos.find((q) => q.call === "K4BBB");
    assert.equal(k.rcvd_exch, "W4G/NG-001");
    assert.equal(k.sent_exch, "W4C/CM-001");
  } finally {
    await stop(browser);
  }
});

test("7. A park log's ADIF has MY_SIG POTA and the other station's park", async () => {
  const { browser, home } = await start();
  try {
    await openNewLog(browser);
    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Parks near you:/);
    await typeAndTab(browser, "Your park", "US-0034");
    await createLog(browser);
    await logContact(browser, "W4AAA");
    await logContact(browser, "N4CCC", { Park: "US-0033" });
    const file = join(home, "park.adi");
    await invoke(browser, "export_adif", { path: file, from: null, to: null });
    const by = Object.fromEntries(records(readFileSync(file, "utf8")).map((r) => [r.CALL, r]));
    assert.equal(by.W4AAA.MY_SIG, "POTA");
    assert.equal(by.W4AAA.MY_SIG_INFO, "US-0034");
    assert.equal(by.N4CCC.SIG, "POTA");
    assert.equal(by.N4CCC.SIG_INFO, "US-0033");
  } finally {
    await stop(browser);
  }
});

test("2c. With no location service, a plugged-in GPS gives the grid", async () => {
  const port = join("/tmp", `qsox-gps-${process.pid}`);
  // A pretend GPS: a pseudo-terminal sending a fix for Mount Mitchell (EM85us) every half second.
  const nmea = "$GNRMC,081836,A,3545.900,N,08215.912,W,000.0,360.0,151226,,,A";
  // (socat splits its address at commas, and NMEA is full of them: the sending loop goes in a script.)
  const script = `${port}.sh`;
  writeFileSync(script, `while true; do echo '${nmea}'; sleep 0.5; done\n`);
  const gps = spawn("socat", [`pty,raw,echo=0,link=${port}`, `SYSTEM:sh ${script}`], { stdio: "ignore" });
  await wait(800);
  assert.ok(existsSync(port), "the pretend GPS port");
  const { browser } = await start({ QSOXCHANGE_TEST_POSITION: "none", QSOXCHANGE_TEST_GPS_PORT: port });
  try {
    await openNewLog(browser);
    await pickType(browser, "At a park (activating)");
    await waitForText(browser, /Grid from the GPS \(qsox-gps-\d+\)\./, 40_000);
    assert.equal(await valueOf(browser, "Grid Locator"), "EM85us");
  } finally {
    await stop(browser);
    gps.kill();
  }
});
