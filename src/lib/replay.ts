// Score replay: the contest as it stood at any minute, from the log and its run (Pace's history), as VK Contest
// Analyzer's Score Replay has it. Pure, so it can be tested on its own (`npm test`).
import type { ContestRun, QsoRow } from "./api.ts";

const MIN = 60_000;

/** A run's contacts, multipliers and score at a minute of its contest (none before the first contact). */
export function runAt(run: ContestRun | null | undefined, minute: number): { qsos: number; mults: number; score: number } {
  let last: [number, number, number, number] = [0, 0, 0, 0];
  for (const p of run?.points ?? []) {
    if (p[0] > minute) break;
    last = p;
  }
  return { qsos: last[1], mults: last[2], score: last[3] };
}

export interface Moment {
  /** Valid contacts on each band by then, in the order given. */
  bands: [string, number][];
  /** Valid contacts in the hour up to then. */
  hour: number;
  /** The latest contacts by then, newest first. */
  latest: QsoRow[];
}

/** The log at `minute` into the contest that started at `start` (ms). */
export function momentAt(qsos: QsoRow[], start: number, minute: number, bandOrder: string[], latest = 8): Moment {
  const until = start + minute * MIN;
  const upTo = qsos.filter((q) => !q.qtc && Date.parse(q.time) <= until).sort((a, b) => Date.parse(a.time) - Date.parse(b.time));
  const valid = upTo.filter((q) => !q.dupe && !q.invalid);
  const counts = new Map<string, number>();
  for (const q of valid) counts.set(q.band, (counts.get(q.band) ?? 0) + 1);
  const rank = (b: string) => bandOrder.indexOf(b) + 1 || 99;
  return {
    bands: [...counts].sort((a, b) => rank(a[0]) - rank(b[0])),
    hour: valid.filter((q) => Date.parse(q.time) > until - 60 * MIN).length,
    latest: upTo.slice(-latest).reverse(),
  };
}
