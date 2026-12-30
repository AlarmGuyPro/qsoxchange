// The storm watch's warnings in words: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { stormText } from "../src/lib/stormtext.ts";

const now = Date.UTC(2026, 11, 30, 4, 0);

test("a storm due soon is now; one later says when", () => {
  assert.match(stormText("storm", now + 10 * 60_000, 95, "your QTH", now), /^⚡ Thunderstorm expected at your QTH now: time to disconnect the antenna$/);
  assert.match(stormText("storm", now + 40 * 60_000, 95, "your QTH", now), /around [^(]+ \(in 40 min\)/);
  assert.match(stormText("storm", now + 150 * 60_000, 99, "AU-1961", now), /Thunderstorm with hail expected at AU-1961 around .* \(in 3 h\)/);
});

test("a gust says its speed", () => {
  assert.match(stormText("gust", now + 30 * 60_000, 71.6, "your QTH", now), /^💨 Gusts of 72 km\/h expected at your QTH around/);
});
