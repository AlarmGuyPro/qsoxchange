// What the next contact is worth: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { qsoValue } from "../src/lib/qsovalue.ts";
import type { QsoRow } from "../src/lib/api.ts";

const row = (band: string, points: number, extra: Partial<QsoRow> = {}) => ({ band, points, dupe: false, invalid: null, ...extra }) as QsoRow;

test("a plain contact and a new multiplier, from the score now", () => {
  // 100 contacts of 3 points (300) times 50 mults: 15,000.
  const rows = Array.from({ length: 100 }, () => row("20m", 3));
  const v = qsoValue(rows, 15_000, 300, 50, "20m")!;
  assert.equal(v.points, 3);
  assert.equal(v.band, "20m");
  assert.equal(Math.round(v.plain), 150); // 3 points x 50 mults
  assert.equal(Math.round(v.mult), 453); // 303 x 51 - 15,000
  assert.equal(Math.round(v.twoMults), 756); // 303 x 52 - 15,000
  assert.equal(v.worth.toFixed(2), "3.02");
});

test("a bonus factor scales them alike", () => {
  const rows = Array.from({ length: 100 }, () => row("20m", 3));
  const plain = qsoValue(rows, 15_000, 300, 50)!;
  const doubled = qsoValue(rows, 30_000, 300, 50)!;
  assert.equal(Math.round(doubled.plain), Math.round(plain.plain * 2));
  assert.equal(doubled.worth, plain.worth);
});

test("the band's own points, once there are enough on it", () => {
  const rows = [...Array.from({ length: 20 }, () => row("80m", 6)), ...Array.from({ length: 3 }, () => row("10m", 1))];
  assert.equal(qsoValue(rows, 10_000, 123, 40, "80m")!.points, 6);
  // Only 3 on 10 m: all bands', the last 50.
  const v = qsoValue(rows, 10_000, 123, 40, "10m")!;
  assert.equal(v.band, null);
  assert.equal(v.points.toFixed(2), (123 / 23).toFixed(2));
});

test("dupes, invalid and pointless contacts don't count; nothing to work from is null", () => {
  const rows = [row("20m", 3, { dupe: true }), row("20m", 0), row("20m", 3, { invalid: "x" })];
  assert.equal(qsoValue(rows, 100, 10, 10), null);
  assert.equal(qsoValue([row("20m", 3)], 0, 0, 0), null);
});
