// What you need, and when bands open to it: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { needPlan, openingsByContinent } from "../src/lib/needplan.ts";
import { workedIndex } from "../src/lib/needed.ts";
import type { DxccEntity, QsoRow } from "../src/lib/api.ts";

const q = (iso: string, band: string, cont: string, dxcc: number, mode = "CW") =>
  ({ time: iso, band, cont, dxcc, mode, lotw_rcvd: "", qsl_rcvd: "" }) as QsoRow;

test("each band's busiest three hours to a continent", () => {
  const qsos = [
    q("2026-12-01T18:10:00Z", "40m", "EU", 230),
    q("2026-12-02T19:20:00Z", "40m", "EU", 230),
    q("2026-12-03T20:05:00Z", "40m", "EU", 230),
    q("2026-12-03T08:00:00Z", "40m", "EU", 230),
    q("2026-12-03T23:30:00Z", "20m", "NA", 291),
    q("2026-12-04T00:30:00Z", "20m", "NA", 291),
  ];
  const o = openingsByContinent(qsos);
  assert.deepEqual(o.get("EU|40m"), { band: "40m", from: 18, width: 3, n: 3 });
  // Across midnight UTC.
  assert.equal(o.get("NA|20m")?.n, 2);
  assert.ok([22, 23].includes(o.get("NA|20m")!.from));
});

test("the countries missing a band: new first, then nearest to done", () => {
  const qsos = [q("2026-12-01T18:10:00Z", "40m", "EU", 230), q("2026-12-01T19:10:00Z", "20m", "EU", 230, "SSB")];
  const ix = workedIndex([], qsos);
  const entities: DxccEntity[] = [
    { dxcc: 230, name: "Germany", prefix: "DL", cont: "EU" },
    { dxcc: 227, name: "France", prefix: "F", cont: "EU" },
  ];
  const plan = needPlan(entities, ix, openingsByContinent(qsos), ["40m", "20m", "15m"]);
  assert.deepEqual(plan.map((r) => [r.name, r.isNew, r.missing.map((m) => m.band)]), [
    ["France", true, ["40m", "20m", "15m"]],
    ["Germany", false, ["15m"]],
  ]);
  // France's 40 m: when 40 m opens to Europe, from the log.
  assert.equal(plan[0].missing[0].open?.from, 17);
  // In CW: Germany's 20 m was phone, so 20 m CW is still missing.
  const cw = needPlan(entities, ix, openingsByContinent(qsos), ["40m", "20m", "15m"], "CW");
  assert.deepEqual(cw.find((r) => r.name === "Germany")!.missing.map((m) => m.band), ["20m", "15m"]);
});
