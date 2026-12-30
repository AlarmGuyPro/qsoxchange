// Lightning near you, in words: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { LIGHTNING_ALLOWED, strikeText } from "../src/lib/lightning.ts";

test("off until Blitzortung agrees", () => {
  assert.equal(LIGHTNING_ALLOWED, false);
});

test("a strike near and closing says to take shelter; a far one to keep an eye on it", () => {
  assert.equal(
    strikeText({ km: 17.2, bearing: 225, compass: "SW", minutes_ago: 2, count: 6, closing: true }),
    "⚡ Lightning 17 km SW, 2 min ago (6 strikes in 15 min), getting closer: disconnect the antenna and take shelter",
  );
  assert.equal(
    strikeText({ km: 28, bearing: 0, compass: "N", minutes_ago: 0, count: 1, closing: null }),
    "⚡ Lightning 28 km N, just now: keep an eye on it",
  );
});
