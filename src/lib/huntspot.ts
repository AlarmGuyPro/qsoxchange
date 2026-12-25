// Hunting: the park (or parks) a typed call is activating, from POTA's and ParksnPeaks' spots.
import type { ParkSpot } from "./api.ts";
import { bandOfKhz } from "./bands.ts";

export interface SpottedPark {
  /** The references, comma-separated, as the Park field takes them: "US-0034" or "US-0034,US-4567" for a two-fer. */
  park: string;
  name: string;
  /** The band of the spot used, and whether it's the entry line's. */
  band: string;
  onMyBand: boolean;
}

/** The station without its portable bits: W4EEE/P and VE3/W4EEE are both W4EEE. */
export function baseCall(call: string): string {
  const parts = call.trim().toUpperCase().split("/").filter((p) => /\d/.test(p) && /[A-Z]/.test(p));
  return parts.sort((a, b) => b.length - a.length)[0] ?? call.trim().toUpperCase();
}

/**
 * The park(s) `call` is spotted at. The newest spot on `band` wins, otherwise the newest on any band; a station
 * spotted at more than one park on that band (a two-fer) gets them all. Null when it isn't spotted.
 */
export function spottedPark(call: string, spots: readonly ParkSpot[], band: string): SpottedPark | null {
  const me = baseCall(call);
  if (!me) return null;
  const mine = spots
    .filter((s) => baseCall(s.activator) === me)
    .map((s) => ({ s, band: bandOfKhz(s.freq_khz) ?? "" }))
    .sort((a, b) => b.s.time.localeCompare(a.s.time));
  if (!mine.length) return null;
  const pick = mine.find((m) => band && m.band === band) ?? mine[0];
  const same = mine.filter((m) => m.band === pick.band);
  const refs = [...new Set(same.map((m) => m.s.reference))];
  const names = [...new Set(same.map((m) => m.s.park_name).filter(Boolean))];
  return { park: refs.join(","), name: names.join(" · "), band: pick.band, onMyBand: !!band && pick.band === band };
}
