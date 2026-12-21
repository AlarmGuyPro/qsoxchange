// Pace targets: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { expectedAt, targetStatus } from "../src/lib/pacetarget.ts";
import type { ContestRun } from "../src/lib/api.ts";

const run = (points: [number, number, number, number][]) => ({ points }) as ContestRun;

test("expected evenly without another year, and along its run with one", () => {
  assert.equal(expectedAt({ kind: "qsos", value: 1000 }, 720, 1440), 500);
  // Last year: 600 of its 1000 QSOs in the first 6 hours of 24.
  const last = run([[0, 1, 1, 3], [360, 600, 100, 1800], [1440, 1000, 150, 4500]]);
  assert.equal(expectedAt({ kind: "qsos", value: 1200 }, 360, 1440, last), 720);
  assert.equal(expectedAt({ kind: "score", value: 9000 }, 1440, 1440, last), 9000);
});

test("the alarm: well behind now, and half an hour ago too", () => {
  const target = { kind: "qsos" as const, value: 1440 }; // one a minute, evenly
  const behind = run([[0, 1, 1, 1], [100, 80, 1, 80], [200, 160, 1, 160]]);
  const s = targetStatus(target, behind, 200, 1440)!;
  assert.equal(Math.round(s.expected), 200);
  assert.equal(s.diff, -40);
  assert.equal(s.alarm, true); // 20% behind now, and at 170 too
  // Just fallen behind: not yet.
  const late = run([[0, 1, 1, 1], [170, 170, 1, 170], [200, 175, 1, 175]]);
  assert.equal(targetStatus(target, late, 200, 1440)!.alarm, false);
  // Ahead: no alarm.
  assert.equal(targetStatus(target, run([[200, 250, 1, 250]]), 200, 1440)!.alarm, false);
  // No target, or not started.
  assert.equal(targetStatus({ kind: "qsos", value: 0 }, behind, 200, 1440), null);
  assert.equal(targetStatus(target, behind, 0, 1440), null);
});
