import { test } from "node:test";
import assert from "node:assert/strict";
import { workedIndex } from "../src/lib/needed.ts";
import { awardNews, verdictOf, verdictText, URGENT } from "../src/lib/verdict.ts";
import type { AwardContact, AwardDef } from "../src/lib/awards.ts";

const ix = workedIndex(
  [
    [339, "20m", "PH", true, true],
    [339, "40m", "CW", true, false],
    [291, "20m", "CW", false, false],
  ],
  [],
);

test("verdict: each reason, most wanted first", () => {
  const kinds = (call: string, dxcc: number, band: string, mode: string | null, chase: string | null = null) =>
    verdictOf({ call, dxcc, band, mode }, ix, { chase }).reasons.map((r) => r.kind);
  assert.deepEqual(kinds("3Y0J", 24, "20m", "CW", "3Y0J"), ["chase", "country"]);
  assert.deepEqual(kinds("JA1AA", 339, "17m", "FT8"), ["band", "mode"]);
  assert.deepEqual(kinds("JA1AA", 339, "40m", "CW"), ["lotw"]);
  assert.deepEqual(kinds("JA1AA", 339, "20m", "SSB"), []);
  assert.deepEqual(kinds("W1AW", 291, "20m", "CW"), ["confirm"]);
  // No mode known: only what the band says.
  assert.deepEqual(kinds("W1AW", 291, "15m", null), ["band"]);
  const v = verdictOf({ call: "3Y0J", dxcc: 24, band: "20m", mode: "CW" }, ix, { heading: { short: 190.4, long: 10.4, km: 14321 } });
  assert.ok(v.reasons[0].weight >= URGENT);
  assert.equal(verdictText(v), "New country\nBeam 190° (long path 10°), 14,321 km");
});

test("verdict: an award's new unit, but not the new country again", () => {
  const zones: AwardDef = {
    id: "waz", name: "CQ WAZ", sponsor: "", rulesUrl: "", unitName: "zone", unitsName: "zones",
    unitOf: (c) => (c.cqz ? String(c.cqz) : null),
    units: [{ id: "23", name: "CQ zone 23" }, { id: "25", name: "CQ zone 25" }],
    bands: [], byMode: true, levels: () => [], sources: [],
  };
  const countries: AwardDef = { ...zones, id: "wia", name: "WIA DXCC", unitName: "country", unitOf: (c) => String(c.dxcc), units: [{ id: "24", name: "Bouvet" }] };
  const c = { call: "3Y0J", dxcc: 24, cqz: 23, band: "20m" } as AwardContact;
  const worked = [{ def: zones, units: new Set(["25"]) }, { def: countries, units: new Set<string>() }];
  assert.deepEqual(awardNews(worked, c, "Bouvet"), [{ award: "CQ WAZ", short: "WAZ", unit: "CQ zone 23" }]);
  assert.equal(awardNews(worked, c, null).length, 2);
});
