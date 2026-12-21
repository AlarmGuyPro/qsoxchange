// The end-of-contest report: how the contest went, from the log, as VK Contest Analyzer's breakdowns have it (band
// breakdown, rate, operator time, fatigue, dupes, year on year), in one place, and as text to paste into a soapbox or
// a club report. Pure, so it can be tested on its own (`npm test`).
import type { ContestRun, QsoRow, Score } from "./api.ts";
import { hm, onOff } from "./contestinfo.ts";

const MIN = 60_000;
const HOUR = 60 * MIN;

export interface ReportInput {
  qsos: QsoRow[];
  score: Score;
  call: string;
  contest: { name: string; duration_minutes: number; min_off_minutes?: number | null; bands: string[] };
  /** The contest's start (ms). */
  start: number;
  /** Other years of the same contest (Pace's history), newest first; the current run left out. */
  history?: ContestRun[];
}

export interface BandLine {
  band: string;
  qsos: number;
  points: number;
  /** Multipliers first worked on this band. */
  mults: number;
  dupes: number;
}

export interface Hour {
  /** The hour's start (ms). */
  at: number;
  qsos: number;
  byBand: Record<string, number>;
  /** Minutes of it spent operating (between contacts less than a break apart). */
  onMinutes: number;
}

export interface Report {
  call: string;
  contest: string;
  start: number;
  end: number;
  total: number;
  qsos: number;
  points: number;
  mults: number;
  dupes: number;
  invalid: number;
  on: number;
  off: number;
  /** Breaks of at least the contest's off time, longest first. */
  breaks: { from: number; to: number }[];
  bands: BandLine[];
  modes: [string, number][];
  hours: Hour[];
  best60: { n: number; at: number } | null;
  best10: { n: number; at: number } | null;
  /** Valid contacts an hour, over the time on the air. */
  rate: number;
  /** Hours spent operating (45 minutes or more of it) well under your own rate: where to look for fatigue. */
  slow: Hour[];
  operators: { op: string; qsos: number; on: number }[];
  continents: [string, number][];
  countries: [string, number][];
  countryCount: number;
  dupeCalls: [string, number][];
  invalidWhy: [string, number][];
  lastYear: { year: number; name: string; qsos: number; mults: number; score: number } | null;
}

/** Counts of each, most first. */
function tally(items: string[]): [string, number][] {
  const m = new Map<string, number>();
  for (const i of items) m.set(i, (m.get(i) ?? 0) + 1);
  return [...m].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
}

/** The most contacts in any `width` of time (sliding, not on the clock), and when it started. */
export function bestWindow(times: number[], width: number): { n: number; at: number } | null {
  if (!times.length) return null;
  let best = { n: 0, at: times[0] };
  let lo = 0;
  for (let hi = 0; hi < times.length; hi++) {
    while (times[hi] - times[lo] >= width) lo++;
    if (hi - lo + 1 > best.n) best = { n: hi - lo + 1, at: times[lo] };
  }
  return best;
}

export function contestReport(input: ReportInput): Report {
  const { qsos, score, contest, start } = input;
  const breakMin = contest.min_off_minutes ?? 30;
  const contacts = qsos.filter((q) => !q.qtc);
  const valid = contacts.filter((q) => !q.dupe && !q.invalid);
  const times = valid.map((q) => Date.parse(q.time)).sort((a, b) => a - b);
  const last = times.at(-1) ?? start;
  const end = contest.duration_minutes > 0 ? start + contest.duration_minutes * MIN : last;

  // Time on and off, and the breaks.
  const all = contacts.map((q) => Date.parse(q.time)).sort((a, b) => a - b);
  const time = onOff(all, Math.min(end, Math.max(last, all.at(-1) ?? start)), breakMin);
  const breaks: { from: number; to: number }[] = [];
  for (let i = 1; i < all.length; i++) if (all[i] - all[i - 1] >= breakMin * MIN) breaks.push({ from: all[i - 1], to: all[i] });
  breaks.sort((a, b) => b.to - b.from - (a.to - a.from));

  // By band, in the contest's band order.
  const order = (b: string) => contest.bands.indexOf(b) + 1 || 99;
  const bandMap = new Map<string, BandLine>();
  const line = (b: string) => bandMap.get(b) ?? (bandMap.set(b, { band: b, qsos: 0, points: 0, mults: 0, dupes: 0 }), bandMap.get(b)!);
  for (const q of contacts) {
    const l = line(q.band);
    if (q.dupe) l.dupes++;
    else if (!q.invalid) {
      l.qsos++;
      l.points += q.points;
      if (q.new_mult) l.mults++;
    }
  }
  const bands = [...bandMap.values()].sort((a, b) => order(a.band) - order(b.band) || a.band.localeCompare(b.band));

  // Hour by hour, from the start: contacts on each band, and minutes on the air.
  const hourCount = Math.max(1, Math.ceil((Math.max(end, last + 1) - start) / HOUR));
  const hours: Hour[] = Array.from({ length: hourCount }, (_, i) => ({ at: start + i * HOUR, qsos: 0, byBand: {}, onMinutes: 0 }));
  for (const q of valid) {
    const h = hours[Math.floor((Date.parse(q.time) - start) / HOUR)];
    if (!h) continue;
    h.qsos++;
    h.byBand[q.band] = (h.byBand[q.band] ?? 0) + 1;
  }
  for (let i = 1; i < all.length; i++) {
    if (all[i] - all[i - 1] >= breakMin * MIN) continue;
    // A gap shorter than a break is time operating: spread over the hours it covers.
    for (let t = all[i - 1]; t < all[i]; ) {
      const k = Math.floor((t - start) / HOUR);
      const next = Math.min(all[i], start + (k + 1) * HOUR);
      if (hours[k]) hours[k].onMinutes += (next - t) / MIN;
      t = next;
    }
  }
  const rate = time.on > 0 ? (valid.length / time.on) * HOUR : 0;
  const slow = hours.filter((h) => h.onMinutes >= 45 && h.qsos < rate * 0.6);

  // Operators, where there's more than one.
  const byOp = new Map<string, number[]>();
  for (const q of contacts) {
    const op = q.operator.trim().toUpperCase() || input.call;
    byOp.set(op, [...(byOp.get(op) ?? []), Date.parse(q.time)]);
  }
  const operators =
    byOp.size > 1
      ? [...byOp]
          .map(([op, ts]) => {
            const s = ts.sort((a, b) => a - b);
            return { op, qsos: s.length, on: onOff(s, s.at(-1)!, breakMin).on };
          })
          .sort((a, b) => b.qsos - a.qsos)
      : [];

  const countries = tally(valid.map((q) => q.country ?? "").filter(Boolean));
  const old = input.history?.find((r) => !r.current);
  const lastPoint = old?.points.at(-1);

  return {
    call: input.call,
    contest: contest.name,
    start,
    end,
    total: score.total,
    qsos: score.qsos,
    points: score.groups.reduce((n, g) => n + g.points, 0),
    mults: score.groups.reduce((n, g) => n + g.mults, 0),
    dupes: score.dupes,
    invalid: score.invalid,
    on: time.on,
    off: time.off,
    breaks,
    bands,
    modes: tally(valid.map((q) => q.mode)),
    hours,
    best60: bestWindow(times, HOUR),
    best10: bestWindow(times, 10 * MIN),
    rate,
    slow,
    operators,
    continents: tally(valid.map((q) => q.cont ?? "").filter(Boolean)),
    countries: countries.slice(0, 10),
    countryCount: countries.length,
    dupeCalls: tally(contacts.filter((q) => q.dupe).map((q) => q.call)).slice(0, 5),
    invalidWhy: tally(contacts.filter((q) => q.invalid).map((q) => q.invalid!)),
    lastYear:
      old && lastPoint
        ? { year: new Date(old.start).getUTCFullYear(), name: old.name, qsos: lastPoint[1], mults: lastPoint[2], score: Math.round(lastPoint[3]) }
        : null,
  };
}

const utc = (t: number) => `${new Date(t).toISOString().slice(0, 16).replace("T", " ")}Z`;
const hhmmZ = (t: number) => `${new Date(t).toISOString().slice(11, 16)}Z`;
const signed = (n: number) => (n > 0 ? `+${n.toLocaleString()}` : n.toLocaleString());

/** The report as plain text, to paste into a soapbox, a reflector or a club newsletter. */
export function reportText(r: Report): string {
  const lines: string[] = [];
  lines.push(`${r.contest}: ${r.call}`, `${utc(r.start)} to ${utc(r.end)}`, "");
  lines.push(`Claimed score ${r.total.toLocaleString()}: ${r.qsos.toLocaleString()} QSOs, ${r.points.toLocaleString()} points, ${r.mults} mults`);
  if (r.dupes || r.invalid) lines.push(`Dupes ${r.dupes}, invalid ${r.invalid}`);
  lines.push(`On the air ${hm(r.on)}, off ${hm(r.off)}; ${Math.round(r.rate)} QSOs an hour on the air`);
  if (r.best60) lines.push(`Best 60 minutes: ${r.best60.n} from ${hhmmZ(r.best60.at)}`);
  if (r.best10) lines.push(`Best 10 minutes: ${r.best10.n} (${r.best10.n * 6} an hour) from ${hhmmZ(r.best10.at)}`);
  if (r.lastYear) {
    lines.push(
      `Against ${r.lastYear.year}: ${signed(r.qsos - r.lastYear.qsos)} QSOs, ${signed(r.mults - r.lastYear.mults)} mults, ${signed(r.total - r.lastYear.score)} points of score`,
    );
  }
  lines.push("", "Band   QSOs  Points  Mults  Dupes");
  for (const b of r.bands) {
    lines.push(`${b.band.padEnd(6)}${String(b.qsos).padStart(5)}${String(b.points).padStart(8)}${String(b.mults).padStart(7)}${String(b.dupes).padStart(7)}`);
  }
  if (r.modes.length > 1) lines.push("", `Modes: ${r.modes.map(([m, n]) => `${m} ${n}`).join(", ")}`);
  if (r.continents.length) lines.push("", `Continents: ${r.continents.map(([c, n]) => `${c} ${n}`).join(", ")}`);
  if (r.countries.length) lines.push(`Countries: ${r.countryCount}; most worked ${r.countries.slice(0, 5).map(([c, n]) => `${c} ${n}`).join(", ")}`);
  if (r.operators.length) lines.push("", `Operators: ${r.operators.map((o) => `${o.op} ${o.qsos} (${hm(o.on)} on)`).join(", ")}`);
  lines.push("", "73 de " + r.call);
  return lines.join("\n");
}

/** When each band was open, from the log: valid contacts on each band in each hour of the contest, with stations on
 * one continent or on all. For the report's grid of band by hour. */
export function openings(qsos: QsoRow[], start: number, hours: number, bands: string[], cont = ""): { band: string; counts: number[] }[] {
  const rows = new Map<string, number[]>();
  for (const q of qsos) {
    if (q.qtc || q.dupe || q.invalid || (cont && q.cont !== cont)) continue;
    const h = Math.floor((Date.parse(q.time) - start) / HOUR);
    if (h < 0 || h >= hours) continue;
    const row = rows.get(q.band) ?? Array<number>(hours).fill(0);
    row[h]++;
    rows.set(q.band, row);
  }
  const rank = (b: string) => bands.indexOf(b) + 1 || 99;
  return [...rows].sort((a, b) => rank(a[0]) - rank(b[0])).map(([band, counts]) => ({ band, counts }));
}
