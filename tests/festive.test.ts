// The festive season's touches: the greeting, Santa's round and New Year. `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fireworksNow, inSeason, newYearUtc, santaAt, seasonGreeting } from "../src/lib/festive.ts";
import { expandCw } from "../src/lib/cw.ts";

test("the greeting: MERRY XMAS to Boxing Day, HNY to 6 January, nothing after", () => {
  assert.equal(seasonGreeting(new Date(2026, 11, 1)), "MERRY XMAS");
  assert.equal(seasonGreeting(new Date(2026, 11, 26)), "MERRY XMAS");
  assert.equal(seasonGreeting(new Date(2026, 11, 27)), "HNY");
  assert.equal(seasonGreeting(new Date(2027, 0, 6)), "HNY");
  assert.equal(seasonGreeting(new Date(2027, 0, 7)), "");
  assert.equal(inSeason(new Date(2027, 0, 7)), false);
  assert.equal(inSeason(new Date(2026, 10, 30)), false);
  // Outside the season, TU {SEASON} is just TU.
  assert.match(expandCw("TU {SEASON}", { mycall: "VK2YI", call: "", nr: "", exch: "" }), /^TU( MERRY XMAS| HNY)?$/);
});

test("Santa follows midnight from the date line westward, on Christmas Eve only", () => {
  assert.equal(santaAt(new Date(Date.UTC(2026, 11, 24, 11, 59))), null);
  assert.equal(santaAt(new Date(Date.UTC(2026, 11, 24, 12)))!.lon, 180);
  assert.equal(santaAt(new Date(Date.UTC(2026, 11, 25, 0)))!.lon, 0, "midnight at Greenwich at 0000Z");
  assert.equal(santaAt(new Date(Date.UTC(2026, 11, 25, 12))), null);
});

test("New Year: the countdown within a day of 0000Z, and a minute of fireworks after it", () => {
  assert.equal(newYearUtc(new Date(Date.UTC(2026, 11, 31, 1))), Date.UTC(2027, 0, 1));
  assert.equal(newYearUtc(new Date(Date.UTC(2026, 11, 30, 23))), null);
  assert.equal(fireworksNow(new Date(Date.UTC(2027, 0, 1, 0, 0, 30))), true);
  assert.equal(fireworksNow(new Date(new Date(2027, 0, 1).getTime() + 30_000)), true, "at midnight where you are");
});
