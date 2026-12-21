// The 10-minute band-change rule: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bandLock, multiSingle } from "../src/lib/bandrule.ts";
import type { QsoRow } from "../src/lib/api.ts";

const T = Date.parse("2026-11-28T00:00:00Z");
const q = (min: number, band: string) => ({ time: new Date(T + min * 60_000).toISOString(), band }) as QsoRow;

test("ten minutes from the first contact on the band it's on now", () => {
  const lock = bandLock([q(0, "20m"), q(3, "20m"), q(12, "40m"), q(14, "40m"), q(15, "40m")])!;
  assert.equal(lock.band, "40m");
  assert.equal((lock.since - T) / 60_000, 12);
  assert.equal((lock.until - T) / 60_000, 22);
  assert.equal(bandLock([]), null);
});

test("only multi-operator, single-transmitter entries", () => {
  assert.equal(multiSingle({ "CATEGORY-OPERATOR": "MULTI-OP", "CATEGORY-TRANSMITTER": "ONE" }), true);
  assert.equal(multiSingle({ "CATEGORY-OPERATOR": "MULTI-OP", "CATEGORY-TRANSMITTER": "TWO" }), false);
  assert.equal(multiSingle({ "CATEGORY-OPERATOR": "SINGLE-OP", "CATEGORY-TRANSMITTER": "ONE" }), false);
});
