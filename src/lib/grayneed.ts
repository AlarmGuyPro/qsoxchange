// The gray line and the countries you need: those in it with you now, and those that will be at your next sunrise
// and sunset (the times for a long-path or low-band contact). Pure, so it can be tested on its own (`npm test`).
import { gray, sunEvents } from "./contestinfo.ts";

export interface Place {
  dxcc: number;
  name: string;
  lat: number;
  lon: number;
  /** Never worked, or worked but not confirmed. */
  need: "new" | "confirm";
}

export interface Shared {
  /** Your sunrise or sunset. */
  kind: "sunrise" | "sunset";
  at: Date;
  /** The needed countries in the gray line then, new ones first. */
  places: Place[];
}

const order = (a: Place, b: Place) => (a.need === b.need ? a.name.localeCompare(b.name) : a.need === "new" ? -1 : 1);

/** The needed countries in the gray line at `at`. */
export function inGrayAt(places: Place[], at: Date): Place[] {
  return places.filter((p) => gray(p.lat, p.lon, at).inGray).sort(order);
}

/** Your gray line now (if you're in it) and at your next sunrise and sunset, with the needed countries that share it. */
export function grayShared(me: { lat: number; lon: number }, places: Place[], now: Date): { now: Shared | null; next: Shared[] } {
  const mine = gray(me.lat, me.lon, now);
  // In it now: at the sunrise or sunset nearest.
  const e = mine.inGray && mine.nearest != null ? (mine.nearest <= 0 ? mine.last : mine.next) : null;
  const nowShared: Shared | null = e ? { kind: e.kind, at: e.at, places: inGrayAt(places, now) } : null;
  const next = sunEvents(me.lat, me.lon, now)
    .filter((e) => e.at.getTime() > now.getTime() && (!nowShared || e.at.getTime() !== nowShared.at.getTime()))
    .slice(0, 2)
    .map((ev) => ({ kind: ev.kind, at: ev.at, places: inGrayAt(places, ev.at) }));
  return { now: nowShared, next };
}
