// What's been worked across every log, and so what a spotted or decoded station is needed for.
import type { QsoRow } from "./api";

/** A country worked on a band in a mode class, and whether it's confirmed: from `worked_all`. */
export type Worked = [dxcc: number, band: string, mode: string, confirmed: boolean];

/** Most wanted first: a new country, one new on its band or in its mode, or one still to be confirmed. */
export type Need = "country" | "band" | "mode" | "confirm";

export interface WorkedIndex {
  dxcc: Set<number>;
  /** `${dxcc}|${band}` */
  dxccBand: Set<string>;
  /** `${dxcc}|${PH, CW or DG}` */
  dxccMode: Set<string>;
  /** `${dxcc}|${band}` confirmed by LoTW or card. */
  confirmed: Set<string>;
}

const classOf = (mode: string) =>
  ["PH", "SSB", "USB", "LSB", "AM", "FM", "DIGITALVOICE"].includes(mode) ? "PH" : mode === "CW" ? "CW" : "DG";

/** The other logs' rows and the open log's together. */
export function workedIndex(all: readonly Worked[], qsos: readonly QsoRow[]): WorkedIndex {
  const ix: WorkedIndex = { dxcc: new Set(), dxccBand: new Set(), dxccMode: new Set(), confirmed: new Set() };
  const add = (dxcc: number, band: string, mode: string, confirmed: boolean) => {
    ix.dxcc.add(dxcc);
    ix.dxccBand.add(`${dxcc}|${band}`);
    ix.dxccMode.add(`${dxcc}|${mode}`);
    if (confirmed) ix.confirmed.add(`${dxcc}|${band}`);
  };
  for (const [dxcc, band, mode, confirmed] of all) add(dxcc, band, mode, confirmed);
  for (const q of qsos) {
    if (q.dxcc == null || q.qtc) continue;
    add(q.dxcc, q.band, classOf(q.mode), q.lotw_rcvd?.toUpperCase() === "Y" || q.qsl_rcvd?.toUpperCase() === "Y");
  }
  return ix;
}

/** What a station in `dxcc` on `band` in `mode` ("" or null if not known) is needed for, among `levels`. */
export function needOf(
  ix: WorkedIndex,
  dxcc: number | null | undefined,
  band: string | null | undefined,
  mode: string | null | undefined,
  levels: readonly string[] = ["country", "band", "mode", "confirm"],
): Need | null {
  if (dxcc == null) return null;
  const found: Need[] = [];
  if (!ix.dxcc.has(dxcc)) found.push("country");
  else {
    if (band && !ix.dxccBand.has(`${dxcc}|${band}`)) found.push("band");
    if (mode && !ix.dxccMode.has(`${dxcc}|${classOf(mode)}`)) found.push("mode");
    if (band && ix.dxccBand.has(`${dxcc}|${band}`) && !ix.confirmed.has(`${dxcc}|${band}`)) found.push("confirm");
  }
  return found.find((n) => levels.includes(n)) ?? null;
}
