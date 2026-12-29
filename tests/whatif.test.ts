// "What if?": what a new multiplier is worth now. `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { multWorth } from "../src/lib/whatif.ts";

const one = (qsos: number, points: number, mults: number) => ({ qsos, points, mults, score: points * mults });

test("a mult adds the contact's points times one more mult, and the mults' worth of points", () => {
  // 100 contacts at 3 points, 40 mults: 300 × 40 = 12,000. One more mult: 303 × 41 = 12,423.
  const w = multWorth({ formula: "points_times_mults", scoreGroups: [], groups: [one(100, 300, 40)] }, "20m")!;
  assert.equal(w.mult, 423);
  assert.equal(w.qso, 120); // 3 points × 40 mults
  assert.equal(w.contacts, 4);
});

test("points-only contests have no what-if, nor a log with no contacts yet", () => {
  assert.equal(multWorth({ formula: "sum_points", scoreGroups: [], groups: [one(10, 10, 0)] }, "20m"), null);
  assert.equal(multWorth({ formula: "points_times_mults", scoreGroups: [], groups: [one(0, 0, 0)] }, "20m"), null);
});

test("bands counted apart use their own group", () => {
  const input = {
    formula: "points_times_mults" as const,
    scoreGroups: [
      { name: "HF", bands: ["20m", "40m"] },
      { name: "VHF", bands: ["2m"] },
    ],
    groups: [one(100, 100, 10), one(10, 20, 2)],
  };
  // VHF: 20 points × 2 mults; one more: 22 × 3 = 66, +26.
  assert.equal(multWorth(input, "2m")!.mult, 26);
  assert.equal(multWorth(input, "6m"), null);
});
