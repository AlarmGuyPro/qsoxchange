import { test } from "node:test";
import assert from "node:assert/strict";
import { countrySlots, needOf, workedIndex } from "../src/lib/needed.ts";

test("needed: new country, band, mode, then unconfirmed", () => {
  const ix = workedIndex([[339, "20m", "PH", false], [291, "20m", "CW", true]], []);
  assert.equal(needOf(ix, 108, "20m", "FT8"), "country");
  assert.equal(needOf(ix, 339, "40m", "SSB"), "band");
  assert.equal(needOf(ix, 339, "20m", "CW"), "mode");
  assert.equal(needOf(ix, 339, "20m", "SSB"), "confirm");
  assert.equal(needOf(ix, 291, "20m", "CW"), null);
  assert.equal(needOf(ix, 339, "40m", "CW", ["country"]), null);
  assert.equal(needOf(ix, 339, "20m", "CW", ["country", "confirm"]), "confirm");
  assert.equal(needOf(ix, null, "20m", "CW"), null);
  assert.deepEqual([...countrySlots(ix, 339)], [["20m|PH", "worked"]]);
});
