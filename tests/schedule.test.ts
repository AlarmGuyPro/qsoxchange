// When contests run, from their schedule rules: `npm test`. The dates are the sponsors' own (ARRL's calendar, the
// WIA's pages) for the years given.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { calendar, exchangeText, nextRun, runs, span } from "../src/lib/schedule.ts";
import type { ContestDef, Schedule } from "../src/lib/api.ts";

/** A contest with just what the schedule needs. */
function contest(id: string, schedule: Schedule[], duration_minutes = 1440, default_start_utc = "00:00"): ContestDef {
  return { id, name: id, schedule, duration_minutes, default_start_utc, modes: ["CW"], exchange: ["rst"], number_label: "" } as unknown as ContestDef;
}

/** The starts in a year, as "YYYY-MM-DD HH:MM" UTC. */
function startsIn(c: ContestDef, year: number): string[] {
  return runs(c, new Date(Date.UTC(year, 0, 1)), new Date(Date.UTC(year + 1, 0, 1)))
    .filter((r) => r.start.getUTCFullYear() === year)
    .map((r) => r.start.toISOString().slice(0, 16).replace("T", " "));
}

test("a full weekend: both its days in the month", () => {
  // CQ WW SSB 2026: 31 October is a Saturday, but 1 November isn't October, so the last full weekend is the 24th.
  assert.deepEqual(startsIn(contest("cqww", [{ month: 10, weekend: "last", at: ["00:00"] }]), 2026), ["2026-10-24 00:00"]);
  // ARRL DX CW 2027, third full weekend of February: 20-21 February.
  assert.deepEqual(startsIn(contest("dx", [{ month: 2, weekend: "third", at: ["00:00"] }]), 2027), ["2027-02-20 00:00"]);
  // ARRL Field Day 2027, fourth full weekend of June: 26-27 June.
  assert.deepEqual(startsIn(contest("fd", [{ month: 6, weekend: "fourth", at: ["18:00"] }]), 2027), ["2027-06-26 18:00"]);
});

test("a Friday start: the day before the weekend", () => {
  // ARRL 160 2026: 4-6 December, from 2200 UTC Friday.
  assert.deepEqual(startsIn(contest("160", [{ month: 12, weekend: "first", offset_days: -1, at: ["22:00"] }], 2520), 2026), [
    "2026-12-04 22:00",
  ]);
});

test("never on the 1st: RTTY Roundup", () => {
  const rtty = contest("rtty", [{ month: 1, weekend: "first", at: ["18:00"], not_first: true }], 1800);
  assert.deepEqual(startsIn(rtty, 2027), ["2027-01-02 18:00"]);
  // 1 January 2022 was a Saturday: a week later.
  assert.deepEqual(startsIn(rtty, 2022), ["2022-01-08 18:00"]);
});

test("the nth weekday, and the weekend before a Monday", () => {
  // NAQP RTTY, last Saturday of February 2027.
  assert.deepEqual(startsIn(contest("naqp", [{ month: 2, nth: "last", day: "sat", at: ["18:00"] }]), 2027), ["2027-02-27 18:00"]);
  // VK Shires 2026: the weekend before the second Monday in June (8 June) starts Saturday 6 June.
  assert.deepEqual(startsIn(contest("shires", [{ month: 6, nth: "second", day: "mon", offset_days: -2 }], 2880), 2026), [
    "2026-06-06 00:00",
  ]);
});

test("the weekend closest to a date: Remembrance Day", () => {
  const rd = contest("rd", [{ month: 8, near: 15, at: ["03:00"] }]);
  assert.deepEqual(startsIn(rd, 2026), ["2026-08-15 03:00"]); // the 15th is a Saturday
  assert.deepEqual(startsIn(rd, 2027), ["2027-08-14 03:00"]); // the 15th is a Sunday
});

test("weekly, past midnight: CWT", () => {
  const cwt = contest("cwt", [{ weekly: true, day: "wed", at: ["13:00", "19:00", "27:00", "31:00"] }], 60);
  const week = runs(cwt, new Date("2026-12-20T00:00Z"), new Date("2026-12-27T00:00Z")).map((r) => r.start.toISOString());
  assert.deepEqual(week, ["2026-12-23T13:00:00.000Z", "2026-12-23T19:00:00.000Z", "2026-12-24T03:00:00.000Z", "2026-12-24T07:00:00.000Z"]);
});

test("a whole month, and exact dates", () => {
  const ross = contest("ross", [{ month: 1, date: 1 }], 44640);
  const r = runs(ross, new Date("2027-01-15T00:00Z"), new Date("2027-01-16T00:00Z"))[0];
  assert.equal(r.start.toISOString(), "2027-01-01T00:00:00.000Z");
  assert.equal(r.end.toISOString(), "2027-02-01T00:00:00.000Z");
  const stew = contest("stew", [{ dates: ["2026-12-26 15:00"] }]);
  assert.deepEqual(startsIn(stew, 2026), ["2026-12-26 15:00"]);
  assert.deepEqual(startsIn(stew, 2027), []);
});

test("on now and coming up", () => {
  const now = new Date("2026-10-24T12:00Z");
  const cqww = contest("cqww", [{ month: 10, weekend: "last" }], 2880);
  const wag = contest("wag", [{ month: 10, weekend: "third", at: ["15:00"] }]);
  const ft = contest("ft", [{ month: 12, weekend: "first", at: ["18:00"] }]);
  const cwt = contest("cwt", [{ weekly: true, day: "wed", at: ["13:00"] }], 60);
  const { on, soon } = calendar([cqww, wag, ft, cwt], now);
  assert.deepEqual(on.map((r) => r.contest.id), ["cqww"]);
  assert.equal(span(on[0].end.getTime() - now.getTime()), "1 d 12 h");
  assert.deepEqual(soon.map((r) => r.contest.id), ["cwt"]);
  // The next one, for New log's start: the one on now, or the coming one.
  assert.equal(nextRun(cqww, now)?.start.toISOString(), "2026-10-24T00:00:00.000Z");
  assert.equal(nextRun(wag, now)?.start.toISOString(), "2027-10-16T15:00:00.000Z");
});

test("what to listen for", () => {
  const c = { ...contest("x", []), exchange: ["rst", "number"], number_label: "CQ zone" } as ContestDef;
  assert.equal(exchangeText(c), "RST + CQ zone");
});

test("every built-in contest's schedule finds a date in the next year", () => {
  // Read the rules from the contest files as the app does (only the parts the schedule needs).
  const dir = new URL("../src-tauri/contests/", import.meta.url);
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".toml"))) {
    const text = readFileSync(new URL(file, dir), "utf8");
    if (!text.includes("[[schedule]]")) continue;
    if (/^dates = /m.test(text)) continue; // set each year
    const top = text.split(/^\[/m)[0];
    const duration = Number(top.match(/^duration_minutes = (\d+)/m)?.[1]);
    const start = top.match(/^default_start_utc = "([^"]+)"/m)?.[1] ?? "00:00";
    const schedule = text
      .split("[[schedule]]")
      .slice(1)
      .map((block) => {
        const s: Record<string, unknown> = {};
        for (const line of block.split("\n")) {
          const m = line.match(/^(\w+) = (.+)$/);
          if (m) s[m[1]] = JSON.parse(m[2]);
        }
        return s as Schedule;
      });
    const c = contest(file, schedule, duration, start);
    assert.ok(nextRun(c, new Date("2026-12-20T00:00Z")), `${file}: no date in the next year`);
  }
});
