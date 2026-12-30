// Lightning detected near you, for the storm watch: from Blitzortung.org, the volunteer lightning network. Not used
// until Blitzortung has agreed to QSOXchange using its data, as its terms ask (a request has gone to it). When it
// says yes, this is the one switch, with STRIKES_ALLOWED in src-tauri/src/strikes.rs.
export const LIGHTNING_ALLOWED = false;

/** How often it looks, while it's on: lightning moves faster than a forecast changes. */
export const LIGHTNING_EVERY_MS = 3 * 60_000;

export type Near = { km: number; bearing: number; compass: string; minutes_ago: number; count: number; closing: boolean | null };

/** "⚡ Lightning 17 km SW, 2 min ago (6 strikes in 15 min), getting closer: disconnect the antenna and take shelter". */
export function strikeText(n: Near): string {
  const ago = n.minutes_ago < 1 ? "just now" : `${n.minutes_ago} min ago`;
  const many = n.count > 1 ? ` (${n.count} strikes in 15 min)` : "";
  const trend = n.closing === true ? ", getting closer" : n.closing === false ? ", not getting closer" : "";
  const act = n.km <= 15 || n.closing ? ": disconnect the antenna and take shelter" : ": keep an eye on it";
  return `⚡ Lightning ${Math.round(n.km)} km ${n.compass}, ${ago}${many}${trend}${act}`;
}
