// The 10-minute rule of multi-operator, single-transmitter entries (CQ WW, the 9A DX Contest and others): once on a
// band, the station stays there for 10 minutes from its first contact on it. Pure, so it can be tested on its own.
import type { QsoRow } from "./api.ts";

const MIN = 60_000;

export interface BandLock {
  /** The band the station is on, from its latest contact. */
  band: string;
  /** Its first contact on that band since it came to it, and when it may change band (ms). */
  since: number;
  until: number;
}

/** Where the 10-minute rule has the station, from its contacts (dupes too: they were transmitted). */
export function bandLock(qsos: QsoRow[], minutes = 10): BandLock | null {
  const sent = qsos
    .filter((q) => !q.qtc)
    .map((q) => ({ band: q.band, t: Date.parse(q.time) }))
    .sort((a, b) => a.t - b.t);
  const last = sent.at(-1);
  if (!last) return null;
  let i = sent.length - 1;
  while (i > 0 && sent[i - 1].band === last.band) i--;
  return { band: last.band, since: sent[i].t, until: sent[i].t + minutes * MIN };
}

/** Whether an entry's categories make it multi-operator, single-transmitter, where the rule applies. */
export function multiSingle(categories: Record<string, string>): boolean {
  const op = (categories["CATEGORY-OPERATOR"] ?? "").toUpperCase();
  const tx = (categories["CATEGORY-TRANSMITTER"] ?? "").toUpperCase();
  return op.startsWith("MULTI") && tx === "ONE";
}
