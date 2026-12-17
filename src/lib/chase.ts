// The chase list: stations and countries being chased, and when one is on the air or done.
import type { WorkedIndex } from "./needed";

export interface ChaseItem {
  kind: "call" | "dxcc";
  /** A station's call, for kind "call". */
  call?: string;
  /** A DXCC number, for kind "dxcc". */
  dxcc?: number;
  /** What it's shown as: the call, or the country's name. */
  name: string;
  /** The bands it's wanted on; none for any. */
  bands: string[];
  added: string;
}

/** Whether a station `call` in `dxcc` on `band` is what `item` chases. A portable call (3Y0J/P) is its station. */
export function chaseMatches(item: ChaseItem, call: string, dxcc: number | null | undefined, band: string | null | undefined): boolean {
  if (item.bands.length && (!band || !item.bands.includes(band))) return false;
  if (item.kind === "dxcc") return dxcc != null && dxcc === item.dxcc;
  const want = item.call ?? "";
  return call === want || call.split("/").includes(want);
}

/** Whether it's been worked, on every band it's wanted on. `calls` holds the bands each call has been worked on. */
export function chaseDone(item: ChaseItem, ix: WorkedIndex, calls: ReadonlyMap<string, readonly string[]>): boolean {
  if (item.kind === "dxcc") {
    if (item.dxcc == null) return false;
    return item.bands.length ? item.bands.every((b) => ix.dxccBand.has(`${item.dxcc}|${b}`)) : ix.dxcc.has(item.dxcc);
  }
  const worked = calls.get(item.call ?? "") ?? [];
  return item.bands.length ? item.bands.every((b) => worked.includes(b)) : worked.length > 0;
}

/** Bands typed as "20 40 6m 70cm": each as the log names it. */
export function parseBands(text: string): string[] {
  return [
    ...new Set(
      text
        .toLowerCase()
        .split(/[\s,]+/)
        .filter(Boolean)
        .map((t) => (/^\d+(\.\d+)?$/.test(t) ? `${t}m` : t)),
    ),
  ];
}
