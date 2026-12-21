// What you still need, country by country, and when each band usually opens to it: the bands (in a mode, or any) a
// country is still missing, and from your own log the UTC hours each band has been busiest with its continent. Pure,
// so it can be tested on its own (`npm test`).
import type { DxccEntity, QsoRow } from "./api.ts";
import { classOf, type WorkedIndex } from "./needed.ts";

/** The busiest run of `width` UTC hours on a band to a continent, from the log: where to look for it. */
export interface Opening {
  band: string;
  /** UTC hour it starts, 0 to 23, and how many contacts in it. */
  from: number;
  width: number;
  n: number;
}

/** Each band's busiest hours to each continent: `${cont}|${band}` to its opening. */
export function openingsByContinent(qsos: readonly QsoRow[], width = 3): Map<string, Opening> {
  const hours = new Map<string, number[]>();
  for (const q of qsos) {
    if (q.qtc || !q.cont || !q.band) continue;
    const k = `${q.cont}|${q.band}`;
    const h = hours.get(k) ?? Array<number>(24).fill(0);
    h[new Date(q.time).getUTCHours()]++;
    hours.set(k, h);
  }
  const out = new Map<string, Opening>();
  for (const [k, h] of hours) {
    // The most contacts; between windows as busy, the one centred on the busiest hour.
    let best = { from: 0, n: -1, mid: -1 };
    for (let from = 0; from < 24; from++) {
      let n = 0;
      for (let i = 0; i < width; i++) n += h[(from + i) % 24];
      const mid = h[(from + Math.floor(width / 2)) % 24];
      if (n > best.n || (n === best.n && mid > best.mid)) best = { from, n, mid };
    }
    out.set(k, { band: k.split("|")[1], from: best.from, width, n: best.n });
  }
  return out;
}

export interface NeedRow {
  dxcc: number;
  name: string;
  prefix: string;
  cont: string;
  /** Never worked. */
  isNew: boolean;
  /** The bands it's still missing (in the mode class, or at all), with when each opens to its continent. */
  missing: { band: string; open: Opening | null }[];
}

/** The countries still missing a band (in `cls`, "PH", "CW" or "DG", or any mode for ""), new ones first, then those
 * missing fewest bands (nearest to done). */
export function needPlan(entities: readonly DxccEntity[], ix: WorkedIndex, opens: Map<string, Opening>, bands: readonly string[], cls = ""): NeedRow[] {
  const rows: NeedRow[] = [];
  for (const e of entities) {
    const isNew = !ix.dxcc.has(e.dxcc);
    const has = (b: string) => (cls ? ix.slots.has(`${e.dxcc}|${b}|${cls}`) : ix.dxccBand.has(`${e.dxcc}|${b}`));
    const missing = bands.filter((b) => !has(b)).map((band) => ({ band, open: opens.get(`${e.cont}|${band}`) ?? null }));
    if (missing.length) rows.push({ dxcc: e.dxcc, name: e.name, prefix: e.prefix, cont: e.cont, isNew, missing });
  }
  return rows.sort((a, b) => Number(b.isNew) - Number(a.isNew) || a.missing.length - b.missing.length || a.name.localeCompare(b.name));
}

export { classOf };
