// Score replay: the contest as it stood at any minute. `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { momentAt, runAt } from "../src/lib/replay.ts";
import type { ContestRun, QsoRow } from "../src/lib/api.ts";

const START = Date.parse("2026-12-19T14:00:00Z");
const q = (min: number, call: string, band: string, extra: Partial<QsoRow> = {}) =>
  ({ time: new Date(START + min * 60_000).toISOString(), call, band, dupe: false, invalid: null, ...extra }) as QsoRow;

test("a run at a minute: the last point by then", () => {
  const run = { points: [[5, 1, 1, 6], [30, 2, 3, 36], [90, 3, 3, 54]] } as ContestRun;
  assert.deepEqual(runAt(run, 0), { qsos: 0, mults: 0, score: 0 });
  assert.deepEqual(runAt(run, 30), { qsos: 2, mults: 3, score: 36 });
  assert.deepEqual(runAt(run, 89), { qsos: 2, mults: 3, score: 36 });
  assert.deepEqual(runAt(null, 89), { qsos: 0, mults: 0, score: 0 });
});

test("the log at a minute: bands, the hour up to it, the latest contacts", () => {
  const qsos = [
    q(5, "9A1AA", "20m"),
    q(10, "DL1AA", "40m"),
    q(12, "DL1AA", "40m", { dupe: true }),
    q(70, "JA1AA", "20m"),
    q(200, "K1AA", "15m"),
  ];
  const m = momentAt(qsos, START, 75, ["40m", "20m", "15m"], 3);
  assert.deepEqual(m.bands, [["40m", 1], ["20m", 2]]);
  assert.equal(m.hour, 1); // only JA1AA at 70: the hour up to 75 starts after 15
  assert.deepEqual(m.latest.map((x) => x.call), ["JA1AA", "DL1AA", "DL1AA"]);
});
