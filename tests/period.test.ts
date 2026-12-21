// Operating periods and time blocks: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { periodAt } from "../src/lib/contestinfo.ts";

const S = Date.parse("2027-02-27T02:00:00Z");
const at = (min: number) => S + min * 60_000;

test("periods, and the break between them", () => {
  // JWMFD: 0 to 9 hours, then 15 to 24.
  const c = { duration_minutes: 1440, blocks: { minutes: 60 }, sessions: [{ start_minute: 0, minutes: 540 }, { start_minute: 900, minutes: 540 }] };
  assert.deepEqual(periodAt(c, S, at(30)), { kind: "session", index: 1, count: 2, until: at(540) });
  assert.deepEqual(periodAt(c, S, at(600)), { kind: "break", index: 2, count: 2, until: at(900) });
  assert.deepEqual(periodAt(c, S, at(1000)), { kind: "session", index: 2, count: 2, until: at(1440) });
  assert.equal(periodAt(c, S, at(-10)), null);
  assert.equal(periodAt(c, S, at(1500)), null);
});

test("time blocks", () => {
  const c = { duration_minutes: 1440, blocks: { minutes: 60 }, sessions: [] };
  assert.deepEqual(periodAt(c, S, at(125)), { kind: "block", index: 3, count: 24, until: at(180) });
  assert.equal(periodAt({ ...c, blocks: null }, S, at(125)), null);
});
