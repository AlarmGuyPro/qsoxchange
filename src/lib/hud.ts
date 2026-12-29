// The HUDs, as VK Contest Analyzer has them: small windows that stay on top of everything. The mini HUD's score, rate
// and time since the last contact, and the operator HUD's each operator: contacts, rate and time on the air.

import { onOff, rates } from "./contestinfo.ts";

type Row = { time: string; operator: string; dupe?: boolean; invalid?: string | null; qtc?: unknown };

const HOUR = 3_600_000;
const counted = (q: Row) => !q.dupe && !q.invalid && !q.qtc;

export type Mini = {
  /** QSOs an hour, by the last 60 minutes and by the last 10. */
  last60: number;
  last10: number;
  /** Minutes since the last contact, or null before the first. */
  sinceLast: number | null;
};

/** The mini HUD's rates, from the log's counted contacts. */
export function mini(rows: Row[], now: number): Mini {
  const times = rows
    .filter(counted)
    .map((q) => Date.parse(q.time))
    .sort((a, b) => a - b);
  const r = rates(times, now);
  return { last60: r.last60, last10: r.last10, sinceLast: r.sinceLast };
}

export type OperatorStats = {
  op: string;
  qsos: number;
  /** Contacts in the last hour. */
  last60: number;
  /** Time on the air (gaps under half an hour between their contacts), in ms. */
  on: number;
  /** Their share of all the operators' time on the air, 0 to 1. */
  share: number;
  /** Their contacts an hour on the air. */
  rate: number;
  /** When they last logged, in ms. */
  last: number;
};

/** Each operator in a multi-operator log, most contacts first, with who logged last (on now) as `current`. A contact
 * with no operator is the station callsign's. */
export function operators(rows: Row[], station: string, now: number): { list: OperatorStats[]; current: string | null } {
  const byOp = new Map<string, number[]>();
  let current: string | null = null;
  let latest = -Infinity;
  for (const q of rows) {
    if (!counted(q)) continue;
    const op = q.operator.trim().toUpperCase() || station.toUpperCase();
    const t = Date.parse(q.time);
    byOp.set(op, [...(byOp.get(op) ?? []), t]);
    if (t > latest) {
      latest = t;
      current = op;
    }
  }
  const list = [...byOp].map(([op, ts]) => {
    const s = ts.sort((a, b) => a - b);
    const on = onOff(s, s.at(-1)!).on;
    return {
      op,
      qsos: s.length,
      last60: s.filter((t) => t > now - HOUR && t <= now).length,
      on,
      share: 0,
      rate: on > 0 ? Math.round((s.length / on) * HOUR) : 0,
      last: s.at(-1)!,
    };
  });
  const total = list.reduce((n, o) => n + o.on, 0);
  for (const o of list) o.share = total > 0 ? o.on / total : 0;
  list.sort((a, b) => b.qsos - a.qsos);
  return { list, current };
}
