// When contests run: from each contest's schedule rules, the contests on now and coming up, and what to listen for.
// Pure, so it can be tested on its own (`npm test`).
import type { ContestDef, Schedule } from "./api.ts";

const DAY = 86_400_000;
const NTHS = ["first", "second", "third", "fourth"];
const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/** One running of a contest. */
export interface Run {
  contest: ContestDef;
  start: Date;
  end: Date;
}

/** Midnight UTC on a day. */
const utc = (y: number, m: number, d: number) => Date.UTC(y, m, d);
const daysIn = (y: number, m: number) => new Date(Date.UTC(y, m + 1, 0)).getUTCDate();

/** "13:00" (to "47:59", past 24:00 being the next day) as milliseconds. */
function clock(t: string): number {
  const [h, m] = t.split(":").map(Number);
  return (h * 60 + m) * 60_000;
}

/** The one of these days `nth` asks for: "first" to "fourth", or "last". */
function pick(days: number[], nth: string): number | undefined {
  return nth === "last" ? days[days.length - 1] : days[NTHS.indexOf(nth)];
}

/** The day a yearly rule counts from in a year (midnight UTC), or undefined. */
function baseDay(s: Schedule, y: number): number | undefined {
  const m = (s.month ?? 1) - 1;
  const all = Array.from({ length: daysIn(y, m) }, (_, i) => utc(y, m, i + 1));
  const weekday = (t: number) => new Date(t).getUTCDay();
  if (s.weekend) {
    // A full weekend: its Saturday and Sunday both in the month.
    return pick(all.filter((t) => weekday(t) === 6 && new Date(t + DAY).getUTCMonth() === m), s.weekend);
  }
  if (s.nth && s.day) return pick(all.filter((t) => weekday(t) === DAYS.indexOf(s.day!)), s.nth);
  if (s.near != null) {
    const target = utc(y, m, s.near);
    return all.filter((t) => weekday(t) === 6).sort((a, b) => Math.abs(a - target) - Math.abs(b - target))[0];
  }
  if (s.date != null) return s.date <= all.length ? utc(y, m, s.date) : undefined;
  return undefined;
}

/** A contest's runnings that overlap `from` to `to`. */
export function runs(contest: ContestDef, from: Date, to: Date): Run[] {
  const out: Run[] = [];
  const lo = from.getTime();
  const hi = to.getTime();
  for (const s of contest.schedule ?? []) {
    const minutes = s.minutes ?? contest.duration_minutes;
    const length = minutes * 60_000;
    const at = s.at?.length ? s.at : [contest.default_start_utc];
    const add = (start: number) => {
      if (start < hi && start + length > lo) out.push({ contest, start: new Date(start), end: new Date(start + length) });
    };
    if (s.dates?.length) {
      for (const d of s.dates) add(Date.parse(`${d.replace(" ", "T")}:00Z`));
      continue;
    }
    const offset = (s.offset_days ?? 0) * DAY;
    if (s.weekly && s.day) {
      // Each week's day, from far enough back to catch one still running.
      const first = new Date(lo - length - 2 * DAY);
      let t = utc(first.getUTCFullYear(), first.getUTCMonth(), first.getUTCDate());
      while (new Date(t).getUTCDay() !== DAYS.indexOf(s.day)) t += DAY;
      for (; t + offset < hi; t += 7 * DAY) for (const a of at) add(t + offset + clock(a));
      continue;
    }
    for (let y = from.getUTCFullYear() - 1; y <= to.getUTCFullYear(); y++) {
      const base = baseDay(s, y);
      if (base == null) continue;
      for (const a of at) {
        let start = base + offset + clock(a);
        // Never on the 1st of the month: a week later if any of it would be.
        if (s.not_first) {
          for (let t = start; t < start + length; t += DAY / 4) {
            if (new Date(t).getUTCDate() === 1) {
              start += 7 * DAY;
              break;
            }
          }
        }
        add(start);
      }
    }
  }
  return out.sort((a, b) => a.start.getTime() - b.start.getTime());
}

/** The contests on at `now`, soonest to end first, and those starting in the next `days`, soonest first. */
export function calendar(contests: ContestDef[], now: Date, days = 7): { on: Run[]; soon: Run[] } {
  const until = new Date(now.getTime() + days * DAY);
  const all = contests.flatMap((c) => runs(c, now, until));
  const t = now.getTime();
  return {
    on: all.filter((r) => r.start.getTime() <= t).sort((a, b) => a.end.getTime() - b.end.getTime()),
    soon: all.filter((r) => r.start.getTime() > t).sort((a, b) => a.start.getTime() - b.start.getTime()),
  };
}

/** The next running of a contest from `now` (one going on now included), for New log's start. */
export function nextRun(contest: ContestDef, now: Date): Run | undefined {
  return runs(contest, now, new Date(now.getTime() + 400 * DAY))[0];
}

const MODES: Record<string, string> = { PH: "Phone", CW: "CW", RY: "RTTY", DG: "Digital" };

/** The modes, as people say them: "CW, Phone". */
export function modeNames(contest: ContestDef): string {
  return contest.modes.map((m) => MODES[m] ?? m).join(", ");
}

/** What's sent, to match against what you hear: "RST + CQ zone". */
export function exchangeText(contest: ContestDef): string {
  const parts = contest.exchange.map((f) => {
    switch (f) {
      case "rst":
        return "RST";
      case "serial":
        return "serial number";
      case "number":
        return contest.number_label || "number";
      case "locator":
        return "grid square";
      default:
        return contest.number_label || "text";
    }
  });
  return [...new Set(parts)].join(" + ");
}

/** How long, as "2 d 4 h", "3 h 20 m" or "45 m". */
export function span(ms: number): string {
  const m = Math.max(0, Math.round(ms / 60_000));
  const d = Math.floor(m / 1440);
  const h = Math.floor((m % 1440) / 60);
  if (d) return `${d} d${h ? ` ${h} h` : ""}`;
  if (h) return `${h} h${m % 60 ? ` ${m % 60} m` : ""}`;
  return `${m} m`;
}
