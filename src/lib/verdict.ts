// What a spotted or decoded station is worth to you: each reason, most wanted first, and which way to beam.
import type { WorkedIndex } from "./needed";
import type { AwardContact, AwardDef } from "./awards";

export type ReasonKind = "chase" | "country" | "band" | "mode" | "award" | "confirm" | "lotw";

export interface Reason {
  kind: ReasonKind;
  /** In words, for a tooltip or an alert: "New on 17m". */
  text: string;
  /** For a tag in a list: "17m". */
  short: string;
  weight: number;
}

export interface Heading {
  short: number;
  long: number;
  km: number;
}

export interface Verdict {
  reasons: Reason[];
  /** The reasons' weights added up: for ranking. */
  score: number;
  heading: Heading | null;
}

/** How much each reason is worth. A station with one at URGENT or above is worth interrupting for. */
export const WEIGHT: Record<ReasonKind, number> = { chase: 100, country: 90, band: 50, mode: 40, award: 30, confirm: 20, lotw: 10 };
export const URGENT = 90;

/** What's known about a station on the air. */
export interface StationFacts {
  call: string;
  dxcc: number | null | undefined;
  band: string | null | undefined;
  /** The mode, if the spot or the band plan says: "CW", "FT8". */
  mode: string | null | undefined;
}

/** An award the station would add a unit to. */
export interface AwardNews {
  award: string;
  short: string;
  /** The unit, as the award names it: "CQ zone 23", "VP8". */
  unit: string;
}

/** Phone, CW or data (as needed.ts has it: kept here so this file imports no code, for the tests). */
const classOf = (mode: string) =>
  ["PH", "SSB", "USB", "LSB", "AM", "FM", "DIGITALVOICE"].includes(mode) ? "PH" : mode === "CW" ? "CW" : "DG";

const CLASS_WORDS: Record<string, [string, string]> = { PH: ["phone", "PHONE"], CW: ["CW", "CW"], DG: ["data", "DATA"] };

export function verdictOf(
  f: StationFacts,
  ix: WorkedIndex,
  extra: { chase?: string | null; awards?: readonly AwardNews[]; heading?: Heading | null } = {},
): Verdict {
  const reasons: Reason[] = [];
  const add = (kind: ReasonKind, text: string, short: string) => reasons.push({ kind, text, short, weight: WEIGHT[kind] });
  if (extra.chase) add("chase", `On your chase list: ${extra.chase}`, "CHASE");
  if (f.dxcc != null) {
    const d = f.dxcc;
    if (!ix.dxcc.has(d)) add("country", "New country", "ATNO");
    else {
      const k = `${d}|${f.band}`;
      if (f.band && !ix.dxccBand.has(k)) add("band", `Country new on ${f.band}`, f.band);
      if (f.mode) {
        const cls = classOf(f.mode.toUpperCase());
        if (!ix.dxccMode.has(`${d}|${cls}`)) add("mode", `Country new on ${CLASS_WORDS[cls][0]}`, CLASS_WORDS[cls][1]);
      }
      if (f.band && ix.dxccBand.has(k)) {
        if (!ix.confirmed.has(k)) add("confirm", `Worked on ${f.band}, not confirmed there`, "CFM?");
        else if (!ix.lotw.has(k)) add("lotw", `Confirmed on ${f.band} by card, not LoTW`, "LoTW?");
      }
    }
  }
  for (const a of extra.awards ?? []) add("award", `${a.award}: new ${a.unit}`, a.short);
  reasons.sort((a, b) => b.weight - a.weight);
  return { reasons, score: reasons.reduce((n, r) => n + r.weight, 0), heading: extra.heading ?? null };
}

/** The reasons as a few lines, with the beam heading: for a tooltip. */
export function verdictText(v: Verdict): string {
  const lines = v.reasons.map((r) => r.text);
  if (v.heading) {
    const h = v.heading;
    lines.push(`Beam ${Math.round(h.short)}° (long path ${Math.round(h.long)}°), ${Math.round(h.km).toLocaleString()} km`);
  }
  return lines.join("\n");
}

const SHORT: Record<string, string> = { waz: "WAZ", wpx: "WPX", wac: "WAC", marathon: "DXM" };

/** The units an award has been worked for, from `tally`'s result, once per log. */
export type AwardsWorked = { def: AwardDef; units: Set<string> }[];

/** The awards a station would add a unit to. Only those a spot can tell (by call, country, zone or continent): a
 * state, grid or island isn't in a spot. A new country, already a reason of its own, isn't said again. */
export function awardNews(worked: AwardsWorked, c: AwardContact, newCountry: string | null): AwardNews[] {
  const out: AwardNews[] = [];
  for (const { def, units } of worked) {
    if (def.perBand || def.quota || (def.bandOf && def.bandOf(c.band) === null)) continue;
    const ids = def.unitOf(c);
    for (const id of ids == null ? [] : Array.isArray(ids) ? ids : [ids]) {
      if (units.has(id)) continue;
      if (def.units && !def.units.some((u) => u.id === id)) continue;
      const name = def.units?.find((u) => u.id === id)?.name ?? def.nameOf?.(id) ?? id;
      if (newCountry && name === newCountry) continue;
      out.push({ award: def.name, short: SHORT[def.id] ?? def.name, unit: def.units ? name : `${def.unitName} ${name}` });
    }
  }
  return out;
}
