// Hunting: a typed call's park, from the activator spots: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { baseCall, spottedPark } from "../src/lib/huntspot.ts";
import type { ParkSpot } from "../src/lib/api.ts";

function spot(activator: string, reference: string, freq_khz: number, time: string, park_name = ""): ParkSpot {
  return { activator, reference, program: "POTA", park_name, freq_khz, mode: "SSB", time, spotter: "K4BBB", comments: "", source: "POTA" };
}

const spots = [
  spot("W4EEE/P", "US-0034", 14285, "2026-12-15T17:00:00Z", "Great Smoky Mountains National Park"),
  spot("W4EEE", "US-3949", 7185, "2026-12-15T17:10:00Z", "Kyker Bottoms Refuge"),
  spot("N4CCC", "US-7588", 14250, "2026-12-15T16:50:00Z", "Foothills WMA"),
  spot("N4CCC", "US-3949", 14250, "2026-12-15T16:51:00Z", "Kyker Bottoms Refuge"),
  spot("N4CCC", "US-3949", 14250, "2026-12-15T16:55:00Z", "Kyker Bottoms Refuge"),
];

test("a call is matched without its portable bits", () => {
  assert.equal(baseCall("w4eee/p"), "W4EEE");
  assert.equal(baseCall("VE3/W4EEE"), "W4EEE");
  assert.equal(baseCall("W4EEE/QRP"), "W4EEE");
});

test("the spot on the entry line's band wins", () => {
  const p = spottedPark("W4EEE", spots, "20m");
  assert.equal(p?.park, "US-0034");
  assert.equal(p?.name, "Great Smoky Mountains National Park");
  assert.equal(p?.onMyBand, true);
});

test("otherwise the newest spot, on whatever band", () => {
  const p = spottedPark("W4EEE/P", spots, "15m");
  assert.equal(p?.park, "US-3949");
  assert.equal(p?.band, "40m");
  assert.equal(p?.onMyBand, false);
});

test("a two-fer gets both parks, each once", () => {
  assert.equal(spottedPark("N4CCC", spots, "20m")?.park, "US-3949,US-7588");
});

test("a call that isn't spotted gets nothing", () => {
  assert.equal(spottedPark("AA4DD", spots, "20m"), null);
  assert.equal(spottedPark("W4EE", spots, "20m"), null);
});
