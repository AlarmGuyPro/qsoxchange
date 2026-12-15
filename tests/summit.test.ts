import { test } from "node:test";
import assert from "node:assert/strict";
import { summitRef, sentNumberProblem } from "../src/lib/exchange.ts";
import { summitProgress } from "../src/lib/summit.ts";

test("summit references are tidied, and others refused", () => {
  assert.equal(summitRef("w4c/cm001"), "W4C/CM-001");
  assert.equal(summitRef("W4C/CM 001"), "W4C/CM-001");
  assert.equal(summitRef("VK2/HU-093"), "VK2/HU-093");
  assert.equal(summitRef("9A/DH-001"), "9A/DH-001");
  for (const bad of ["", "W4C", "W4C-CM-001", "W4C/CM-01", "12/CM-001", "US-1234"]) assert.equal(summitRef(bad), null, bad);
});

test("the sent summit is checked in the log setup", () => {
  const sota = { number_rules: "sota", number_label: "Summit" } as Parameters<typeof sentNumberProblem>[0];
  assert.equal(sentNumberProblem(sota, "w4c/cm-001"), null);
  assert.match(sentNumberProblem(sota, "US-1234") ?? "", /summit/);
});

test("a summit is activated by four different stations on the UTC day", () => {
  const q = (time: string, call: string, rcvd = "", dupe = false) => ({ time, call, sent_exch: "W4C/CM-001", rcvd_exch: rcvd, dupe });
  const qsos = [
    q("2026-10-24T15:00:00Z", "W4AAA"),
    q("2026-10-24T15:01:00Z", "W4AAA/P"), // the same station
    q("2026-10-24T15:02:00Z", "K4BBB", "W4G/NG-001"),
    q("2026-10-24T15:03:00Z", "N4CCC", "", true), // a dupe: doesn't count
    q("2026-10-24T15:04:00Z", "N4CCC"),
    q("2026-10-24T15:05:00Z", "AA4DD", "Mt Mitchell"), // not a summit: counts as a station, not summit-to-summit
    q("2026-10-25T00:05:00Z", "W4EEE"), // the next UTC day
  ];
  const [p] = summitProgress(qsos, "2026-10-24");
  assert.deepEqual(p, { summit: "W4C/CM-001", stations: 4, activatedAt: "2026-10-24T15:05:00Z", s2s: 1 });
  assert.deepEqual(summitProgress(qsos, "2026-10-25")[0].stations, 1);
});
