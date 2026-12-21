// Fatigue while operating: time since the last break, and a slow hour against your usual rate. `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fatigue } from "../src/lib/contestinfo.ts";

const MIN = 60_000;
/** Contacts every `every` minutes from minute `from` to before `to`. */
const run = (from: number, to: number, every: number) => Array.from({ length: Math.ceil((to - from) / every) }, (_, i) => (from + i * every) * MIN);

test("on a break, or before the first contact: nothing to say", () => {
  assert.equal(fatigue([], 10 * MIN), null);
  assert.equal(fatigue([0], 45 * MIN), null);
});

test("time since the last break", () => {
  // An hour on, an hour off, then 4 hours 10 minutes on.
  const t = [...run(0, 60, 2), ...run(120, 370, 2)];
  const f = fatigue(t, 370 * MIN)!;
  assert.equal(f.since / MIN, 250);
  assert.equal(f.long, true);
  assert.equal(fatigue(t, 300 * MIN)!.long, false);
});

test("a slow hour against your usual rate", () => {
  // Three hours at 30 an hour, then an hour on the air at 12 an hour.
  const t = [...run(0, 180, 2), ...run(180, 240, 5)];
  const f = fatigue(t, 240 * MIN)!;
  assert.equal(Math.round(f.usual), 30);
  assert.equal(f.lastHour, 11); // 185 to 235: the one at 180 is just over an hour ago
  assert.ok(f.onLastHour >= 55);
  assert.equal(f.slow, true);
  // At the usual rate it isn't slow.
  const steady = run(0, 240, 2);
  assert.equal(fatigue(steady, 240 * MIN)!.slow, false);
});

test("not slow until there are two hours to compare with", () => {
  const t = [...run(0, 60, 2), ...run(60, 120, 10)];
  const f = fatigue(t, 120 * MIN)!;
  assert.equal(f.usual, 0);
  assert.equal(f.slow, false);
});
