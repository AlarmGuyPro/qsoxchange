// "What if?", as VK Contest Analyzer has it: what working one more multiplier now would add to the score, beside what an
// ordinary contact adds, so a mult worth chasing shows as one. Worked out from the score's own groups: one more mult,
// with the contact a contact's usual points, in the group the band counts in.

export type WhatIfInput = {
  formula?: "sum_points" | "points_times_mults" | "block_points_times_mults";
  /** The contest's score groups (bands counted apart, as WIA field days are), or none for one group. */
  scoreGroups: { name: string; bands: string[] }[];
  /** The score's groups, in the same order (one, "Total", when there are no score groups). */
  groups: { qsos: number; points: number; mults: number; score: number }[];
};

export type Worth = {
  /** Points one new multiplier adds now, with the contact that brings it. */
  mult: number;
  /** Points an ordinary contact (no new multiplier) adds now. */
  qso: number;
  /** How many ordinary contacts the mult is worth. */
  contacts: number;
};

/** What a new multiplier on `band` is worth now, or null where multipliers don't multiply (points only), or there's
 * nothing yet to go on. Blocks (the field days' periods) are taken as one, which is near enough to rank by. */
export function multWorth(input: WhatIfInput, band: string): Worth | null {
  if (input.formula === "sum_points") return null;
  const index = input.scoreGroups.length ? input.scoreGroups.findIndex((g) => g.bands.includes(band)) : 0;
  const g = input.groups[index];
  if (!g || g.qsos === 0) return null;
  const each = g.points / g.qsos;
  const now = g.points * g.mults;
  const mult = Math.round((g.points + each) * (g.mults + 1) - now);
  const qso = Math.round(each * g.mults);
  return { mult, qso, contacts: qso > 0 ? Math.round(mult / qso) : 0 };
}
