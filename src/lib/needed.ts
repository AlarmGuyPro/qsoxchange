// What's been worked across every log, and so what a spotted or decoded station is needed for.
import type { QsoRow } from "./api";

/** A country worked on a band in a mode class, whether it's confirmed (LoTW or card), and by LoTW: from `worked_all`. */
export type Worked = [dxcc: number, band: string, mode: string, confirmed: boolean, lotw?: boolean];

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
  /** `${dxcc}|${band}` confirmed by LoTW. */
  lotw: Set<string>;
  /** `${dxcc}|${band}|${PH, CW or DG}`: whether it's been confirmed there. */
  slots: Map<string, boolean>;
}

export const classOf = (mode: string) =>
  ["PH", "SSB", "USB", "LSB", "AM", "FM", "DIGITALVOICE"].includes(mode) ? "PH" : mode === "CW" ? "CW" : "DG";

/** The other logs' rows and the open log's together. */
export function workedIndex(all: readonly Worked[], qsos: readonly QsoRow[]): WorkedIndex {
  const ix: WorkedIndex = { dxcc: new Set(), dxccBand: new Set(), dxccMode: new Set(), confirmed: new Set(), lotw: new Set(), slots: new Map() };
  const add = (dxcc: number, band: string, mode: string, confirmed: boolean, lotw = false) => {
    ix.dxcc.add(dxcc);
    ix.dxccBand.add(`${dxcc}|${band}`);
    ix.dxccMode.add(`${dxcc}|${mode}`);
    if (confirmed) ix.confirmed.add(`${dxcc}|${band}`);
    if (lotw) ix.lotw.add(`${dxcc}|${band}`);
    const k = `${dxcc}|${band}|${mode}`;
    ix.slots.set(k, confirmed || (ix.slots.get(k) ?? false));
  };
  for (const [dxcc, band, mode, confirmed, lotw] of all) add(dxcc, band, mode, confirmed, lotw);
  for (const q of qsos) {
    if (q.dxcc == null || q.qtc) continue;
    const lotw = q.lotw_rcvd?.toUpperCase() === "Y";
    add(q.dxcc, q.band, classOf(q.mode), lotw || q.qsl_rcvd?.toUpperCase() === "Y", lotw);
  }
  return ix;
}

/** A country's bands and mode classes, as `${band}|${class}`: worked or confirmed. */
export function countrySlots(ix: WorkedIndex, dxcc: number): Map<string, "worked" | "confirmed"> {
  const out = new Map<string, "worked" | "confirmed">();
  const prefix = `${dxcc}|`;
  for (const [k, confirmed] of ix.slots) if (k.startsWith(prefix)) out.set(k.slice(prefix.length), confirmed ? "confirmed" : "worked");
  return out;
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
