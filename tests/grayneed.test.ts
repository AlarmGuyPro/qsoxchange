// The gray line and the countries you need: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { grayShared, inGrayAt, type Place } from "../src/lib/grayneed.ts";
import { sunEvents } from "../src/lib/contestinfo.ts";

const SYDNEY = { lat: -33.87, lon: 151.21 };
const places: Place[] = [
  { dxcc: 1, name: "Brisbane-ish", lat: -27.5, lon: 153.0, need: "confirm" },
  { dxcc: 2, name: "London-ish", lat: 51.5, lon: -0.1, need: "new" },
  { dxcc: 3, name: "Lord Howe-ish", lat: -31.5, lon: 159.1, need: "new" },
];

test("at your sunrise: the needed countries in the gray line with you, new ones first", () => {
  const now = new Date("2026-12-21T12:00:00Z");
  const sunrise = sunEvents(SYDNEY.lat, SYDNEY.lon, now).find((e) => e.kind === "sunrise" && e.at > now)!;
  const at = inGrayAt(places, sunrise.at);
  assert.deepEqual(at.map((p) => p.name), ["Lord Howe-ish", "Brisbane-ish"]);
});

test("now, and your next sunrise and sunset", () => {
  // Midday in Sydney: not in the gray line now; next a sunset then a sunrise.
  const r = grayShared(SYDNEY, places, new Date("2026-12-21T02:00:00Z"));
  assert.equal(r.now, null);
  assert.deepEqual(r.next.map((s) => s.kind), ["sunset", "sunrise"]);
  assert.ok(r.next.every((s) => s.places.some((p) => p.name === "Brisbane-ish")));
});
