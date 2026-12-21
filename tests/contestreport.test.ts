// The end-of-contest report: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bestWindow, contestReport, openings, reportText } from "../src/lib/contestreport.ts";
import type { QsoRow, Score } from "../src/lib/api.ts";

const START = Date.parse("2026-10-24T00:00:00Z");
const MIN = 60_000;

/** A contact `min` minutes into the contest. */
function q(min: number, call: string, band: string, extra: Partial<QsoRow> = {}): QsoRow {
  return {
    time: new Date(START + min * MIN).toISOString(),
    call,
    band,
    mode: "PH",
    operator: "",
    points: 3,
    new_mult: false,
    dupe: false,
    invalid: null,
    country: "Japan",
    cont: "AS",
    ...extra,
  } as QsoRow;
}

const score: Score = { groups: [{ name: "", qsos: 5, points: 15, mults: 3, score: 45 }], total: 45, qsos: 5, dupes: 1, invalid: 1, by_band: [] };
const contest = { name: "CQ WW DX SSB", duration_minutes: 48 * 60, min_off_minutes: 30, bands: ["40m", "20m", "15m"] };

const qsos = [
  q(0, "JA1AAA", "20m", { new_mult: true }),
  q(5, "JA2BBB", "20m"),
  q(8, "JA2BBB", "20m", { dupe: true, points: 0 }),
  q(10, "DL1CCC", "40m", { new_mult: true, country: "Germany", cont: "EU" }),
  q(15, "K1DDD", "15m", { new_mult: true, country: "United States", cont: "NA" }),
  // A break of two hours.
  q(135, "JA3EEE", "20m"),
  q(140, "XX9ZZZ", "20m", { invalid: "Not a valid call", points: 0 }),
];

test("the best window slides: it isn't on the clock", () => {
  const t = [0, 50, 55, 59, 61, 62].map((m) => m * MIN);
  assert.deepEqual(bestWindow(t, 10 * MIN), { n: 4, at: 55 * MIN });
  assert.equal(bestWindow([], 10 * MIN), null);
});

test("the report: score, bands, breaks, rate", () => {
  const r = contestReport({ qsos, score, call: "VK2YI", contest, start: START });
  assert.equal(r.total, 45);
  assert.equal(r.mults, 3);
  // In the contest's band order, with the mults first worked on each, and the dupe where it was.
  assert.deepEqual(
    r.bands.map((b) => [b.band, b.qsos, b.points, b.mults, b.dupes]),
    [
      ["40m", 1, 3, 1, 0],
      ["20m", 3, 9, 1, 1],
      ["15m", 1, 3, 1, 0],
    ],
  );
  // The one break: from the last contact before it to the first after.
  assert.equal(r.breaks.length, 1);
  assert.equal((r.breaks[0].to - r.breaks[0].from) / MIN, 120);
  assert.equal(r.on / MIN, 20);
  assert.equal(Math.round(r.rate), 15); // 5 valid in 20 minutes on
  assert.deepEqual(r.best10, { n: 2, at: START }); // 00:00 and 00:05; 00:10 is the next window's
  assert.equal(r.hours.length, 48);
  assert.equal(r.hours[0].qsos, 4);
  assert.equal(r.hours[0].byBand["20m"], 2);
  assert.equal(r.hours[2].qsos, 1);
  assert.deepEqual(r.continents[0], ["AS", 3]);
  assert.equal(r.countryCount, 3);
  assert.deepEqual(r.dupeCalls, [["JA2BBB", 1]]);
  assert.deepEqual(r.invalidWhy, [["Not a valid call", 1]]);
  assert.deepEqual(r.operators, []); // one operator
  assert.equal(r.lastYear, null);
});

test("slow hours: on the air most of the hour, well under your own rate", () => {
  // A good hour of 30, then an hour on the air with only 5.
  const good = Array.from({ length: 30 }, (_, i) => q(i * 2, `JA${i}AA`, "20m"));
  const poor = Array.from({ length: 5 }, (_, i) => q(60 + i * 12, `DL${i}AA`, "20m"));
  const r = contestReport({ qsos: [...good, ...poor], score, call: "VK2YI", contest, start: START });
  assert.deepEqual(r.slow.map((h) => (h.at - START) / 3_600_000), [1]);
});

test("operators, and the year before", () => {
  const multi = [q(0, "JA1AAA", "20m", { operator: "VK2YI" }), q(1, "JA1BBB", "20m", { operator: "VK2ABC" }), q(2, "JA1CCC", "20m", { operator: "VK2ABC" })];
  const history = [{ log_id: 9, name: "CQWW 2025", start: "2025-10-25T00:00:00Z", current: false, points: [[0, 1, 1, 3], [100, 40, 20, 2400]] as [number, number, number, number][] }];
  const r = contestReport({ qsos: multi, score, call: "VK2YI", contest, start: START, history });
  assert.deepEqual(r.operators.map((o) => [o.op, o.qsos]), [["VK2ABC", 2], ["VK2YI", 1]]);
  assert.deepEqual(r.lastYear, { year: 2025, name: "CQWW 2025", qsos: 40, mults: 20, score: 2400 });
  const text = reportText(r);
  assert.match(text, /CQ WW DX SSB: VK2YI/);
  assert.match(text, /Against 2025: -35 QSOs, -17 mults/);
  assert.match(text, /Operators: VK2ABC 2/);
});

test("openings: each band's contacts hour by hour, on one continent or all", () => {
  const rows = [
    q(5, "JA1AAA", "20m"),
    q(70, "DL1AAA", "40m", { cont: "EU" }),
    q(75, "DL2AAA", "40m", { cont: "EU" }),
    q(130, "JA2AAA", "20m"),
    q(135, "XX9ZZZ", "20m", { invalid: "x" }),
  ];
  const all = openings(rows, START, 3, ["40m", "20m"]);
  assert.deepEqual(all, [
    { band: "40m", counts: [0, 2, 0] },
    { band: "20m", counts: [1, 0, 1] },
  ]);
  assert.deepEqual(openings(rows, START, 3, ["40m", "20m"], "EU"), [{ band: "40m", counts: [0, 2, 0] }]);
});
