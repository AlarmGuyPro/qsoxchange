/** A summit activation's progress, worked out from the log: SOTA activates a summit with contacts with four different
 * stations on one UTC day. Works offline. */

/** Contacts with this many different stations activate a summit. */
export const SOTA_NEEDED = 4;

export interface SummitContact {
  time: string;
  call: string;
  sent_exch: string;
  rcvd_exch: string;
  dupe?: boolean;
}

export interface SummitProgress {
  /** The summit, as W4C/CM-001. */
  summit: string;
  /** The different stations worked from it on the day. */
  stations: number;
  /** When the fourth station was worked, or null if it hasn't been yet. */
  activatedAt: string | null;
  /** Summit-to-summit contacts on the day. */
  s2s: number;
}

/** A summit reference as a contact keeps it: W4C/CM-001 (see SUMMIT_REF in exchange.ts for what's typed). */
const LOGGED_SUMMIT = /^(?=[A-Z0-9]*[A-Z])[A-Z0-9]{1,4}\/[A-Z][A-Z0-9]-\d{3}$/;

/** The base callsign, without a /P, /M or /QRP after it, so W4AAA and W4AAA/P are one station. */
const station = (call: string) => call.toUpperCase().replace(/\/(P|M|MM|AM|QRP)$/, "");

/** Each summit's progress on one UTC day ("2026-10-24"), in the order they were first worked from. Dupes don't count. */
export function summitProgress(qsos: SummitContact[], day: string): SummitProgress[] {
  const out = new Map<string, { calls: Set<string>; at: string | null; s2s: number }>();
  const sorted = qsos.filter((q) => !q.dupe && q.time.startsWith(day)).sort((a, b) => a.time.localeCompare(b.time));
  for (const q of sorted) {
    const summit = q.sent_exch.trim().toUpperCase();
    if (!summit) continue;
    const s = out.get(summit) ?? { calls: new Set<string>(), at: null, s2s: 0 };
    s.calls.add(station(q.call));
    if (s.at === null && s.calls.size === SOTA_NEEDED) s.at = q.time;
    // Only a real summit reference (stored tidied, as W4G/NG-001): "MT MITCHELL" in Their summit is flagged, not
    // counted.
    if (LOGGED_SUMMIT.test(q.rcvd_exch.trim())) s.s2s++;
    out.set(summit, s);
  }
  return [...out].map(([summit, s]) => ({ summit, stations: s.calls.size, activatedAt: s.at, s2s: s.s2s }));
}
