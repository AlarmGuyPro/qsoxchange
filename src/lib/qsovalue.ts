// What the next contact is worth, as VK Contest Analyzer's "Next QSO value" has it: in a contest scored as points
// times multipliers, what a plain contact adds to the score, and what one that's a new multiplier (or two, where a
// contact can be a new zone and a new country at once) adds, and so how many plain contacts a new multiplier is worth.
// Pure, so it can be tested on its own (`npm test`).
import type { QsoRow } from "./api.ts";

export interface QsoValue {
  /** Points a contact scores, on average, lately: on the band given where there are enough, otherwise on any. */
  points: number;
  /** The band `points` is from, or null for all bands. */
  band: string | null;
  /** What a plain contact adds to the score, and one that's a new multiplier, or two. */
  plain: number;
  mult: number;
  twoMults: number;
  /** A new multiplier, in plain contacts. */
  worth: number;
}

/**
 * From the score now (`total`, the sum of `points` times `mults`, with any bonus factors), and the recent contacts'
 * points. Worked on the score itself, so a bonus factor scales every figure alike. Null until there's something to
 * work from.
 */
export function qsoValue(rows: QsoRow[], total: number, points: number, mults: number, band = "", recent = 50): QsoValue | null {
  if (total <= 0 || points <= 0 || mults <= 0) return null;
  const valid = rows.filter((q) => !q.qtc && !q.dupe && !q.invalid && q.points > 0);
  const onBand = valid.filter((q) => q.band === band).slice(-recent);
  const use = onBand.length >= 5 ? onBand : valid.slice(-recent);
  if (!use.length) return null;
  const p = use.reduce((n, q) => n + q.points, 0) / use.length;
  const after = (dm: number) => total * (((points + p) * (mults + dm)) / (points * mults) - 1);
  const plain = after(0);
  const mult = after(1);
  return { points: p, band: use === onBand ? band : null, plain, mult, twoMults: after(2), worth: plain > 0 ? mult / plain : 0 };
}
