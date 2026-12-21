/** Calculations for the contest info tile: rate, on and off time, gray line, and
 * whether a spot is of your own call. Pure functions, so they can be tested. */

const MIN = 60_000;
const HOUR = 3_600_000;

export interface Rates {
  /** QSOs an hour, going by the last 10 minutes, the last hour, and the last 100 contacts. */
  last10: number;
  last60: number;
  last100: number | null;
  /** Contacts in each of the last 12 hours, the oldest first. */
  hourly: number[];
  /** Minutes since the last contact, or null if there isn't one. */
  sinceLast: number | null;
}

/** `times`: contact times in ms, oldest first. */
export function rates(times: number[], now: number): Rates {
  const count = (from: number) => {
    let n = 0;
    for (let i = times.length - 1; i >= 0 && times[i] > from; i--) if (times[i] <= now) n++;
    return n;
  };
  const hourly = Array.from({ length: 12 }, (_, i) => {
    const to = now - (11 - i) * HOUR;
    let n = 0;
    for (let k = times.length - 1; k >= 0 && times[k] > to - HOUR; k--) if (times[k] <= to) n++;
    return n;
  });
  const last = times.length ? times[times.length - 1] : null;
  const recent = times.filter((t) => t <= now);
  const k = Math.min(100, recent.length);
  const span = k > 1 ? recent[recent.length - 1] - recent[recent.length - k] : 0;
  return {
    last10: count(now - 10 * MIN) * 6,
    last60: count(now - HOUR),
    last100: span > 0 ? Math.round(((k - 1) / span) * HOUR) : null,
    hourly,
    sinceLast: last == null ? null : Math.max(0, Math.round((now - last) / MIN)),
  };
}

export interface OnOff {
  /** Time spent operating, and time on breaks, in ms. */
  on: number;
  off: number;
  /** Minutes into a break that's going on now, or null when operating. */
  onBreak: number | null;
  /** The longest break so far, in ms. */
  longest: number;
}

/**
 * On and off time, as contests count it: a gap of `breakMin` minutes or more
 * between contacts is a break (off time), shorter ones are operating. Time after
 * the last contact counts up to `until` (now, or the end of the contest).
 */
/** In a contest whose entry says NON-ASSISTED: the reminder that using spots (the cluster, RBN, skimmers) makes it
 * an assisted entry. None otherwise, or where the contest has no assisted category. */
export function assistedNote(view: { contest: { general: boolean }; setup: { categories: Record<string, string> } }): string {
  return !view.contest.general && view.setup.categories["CATEGORY-ASSISTED"] === "NON-ASSISTED"
    ? "Your entry is non-assisted: using spots makes it an assisted entry."
    : "";
}

export function onOff(times: number[], until: number, breakMin = 30): OnOff {
  const limit = breakMin * MIN;
  let on = 0;
  let off = 0;
  let longest = 0;
  const add = (gap: number) => {
    if (gap <= 0) return;
    if (gap >= limit) {
      off += gap;
      longest = Math.max(longest, gap);
    } else {
      on += gap;
    }
  };
  const inside = times.filter((t) => t <= until);
  for (let i = 1; i < inside.length; i++) add(inside[i] - inside[i - 1]);
  let onBreak: number | null = null;
  if (inside.length) {
    const tail = until - inside[inside.length - 1];
    add(tail);
    if (tail >= limit) onBreak = Math.floor(tail / MIN);
  }
  return { on, off, onBreak, longest };
}

/** "3:05" for 3 hours 5 minutes. */
export function hm(ms: number): string {
  const m = Math.max(0, Math.round(ms / MIN));
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`;
}

/** Latitude and longitude (north and east positive) of the middle of a grid square, or null. */
export function locatorToLatLon(loc: string): { lat: number; lon: number } | null {
  const m = /^([A-R]{2})(\d\d)?([A-X]{2})?(\d\d)?$/i.exec(loc.trim());
  if (!m) return null;
  const [f, sq, sub, ext] = [m[1].toUpperCase(), m[2], m[3]?.toUpperCase(), m[4]];
  let lon = (f.charCodeAt(0) - 65) * 20 - 180;
  let lat = (f.charCodeAt(1) - 65) * 10 - 90;
  let w = 20;
  let h = 10;
  if (sq) {
    lon += Number(sq[0]) * 2;
    lat += Number(sq[1]);
    w = 2;
    h = 1;
  }
  if (sub) {
    lon += ((sub.charCodeAt(0) - 65) * 5) / 60;
    lat += ((sub.charCodeAt(1) - 65) * 2.5) / 60;
    w = 5 / 60;
    h = 2.5 / 60;
  }
  if (ext && sub) {
    lon += (Number(ext[0]) * 5) / 600;
    lat += (Number(ext[1]) * 2.5) / 600;
    w = 5 / 600;
    h = 2.5 / 600;
  }
  return { lat: lat + h / 2, lon: lon + w / 2 };
}

const rad = (d: number) => (d * Math.PI) / 180;
const deg = (r: number) => (r * 180) / Math.PI;
const mod = (a: number, n: number) => ((a % n) + n) % n;

/**
 * Sunrise or sunset (the sun's centre 0.833° below the horizon) for a place, on the
 * UTC day of `date`, as a Date; null where the sun doesn't rise or set that day.
 * The almanac method of the Astronomical Almanac, good to a few minutes.
 */
function sunEvent(lat: number, lon: number, date: Date, rising: boolean): Date | null {
  const day0 = Date.UTC(date.getUTCFullYear(), 0, 0);
  const dayOfYear = Math.floor((Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()) - day0) / 86_400_000);
  const lngHour = lon / 15;
  const t = dayOfYear + ((rising ? 6 : 18) - lngHour) / 24;
  const M = 0.9856 * t - 3.289;
  const L = mod(M + 1.916 * Math.sin(rad(M)) + 0.02 * Math.sin(rad(2 * M)) + 282.634, 360);
  let RA = mod(deg(Math.atan(0.91764 * Math.tan(rad(L)))), 360);
  RA += Math.floor(L / 90) * 90 - Math.floor(RA / 90) * 90;
  RA /= 15;
  const sinDec = 0.39782 * Math.sin(rad(L));
  const cosDec = Math.cos(Math.asin(sinDec));
  const cosH = (Math.cos(rad(90.833)) - sinDec * Math.sin(rad(lat))) / (cosDec * Math.cos(rad(lat)));
  if (cosH > 1 || cosH < -1) return null;
  const H = (rising ? 360 - deg(Math.acos(cosH)) : deg(Math.acos(cosH))) / 15;
  const T = H + RA - 0.06571 * t - 6.622;
  const ut = mod(T - lngHour, 24);
  return new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()) + ut * HOUR);
}

export interface SunEvent {
  kind: "sunrise" | "sunset";
  at: Date;
}

/** The sunrises and sunsets within about a day either side of `now`, in time order. */
export function sunEvents(lat: number, lon: number, now: Date): SunEvent[] {
  const out: SunEvent[] = [];
  for (const offset of [-1, 0, 1]) {
    const day = new Date(now.getTime() + offset * 24 * HOUR);
    for (const kind of ["sunrise", "sunset"] as const) {
      const at = sunEvent(lat, lon, day, kind === "sunrise");
      if (at) out.push({ kind, at });
    }
  }
  return out.sort((a, b) => a.at.getTime() - b.at.getTime());
}

/** How close to sunrise or sunset the gray line is felt, in minutes either side. */
export const GRAY_MINUTES = 45;

export interface Gray {
  /** Whether the sun is up there now (null in polar day or night, when it doesn't rise or set). */
  day: boolean | null;
  last: SunEvent | null;
  next: SunEvent | null;
  /** Minutes from `now` to the nearest sunrise or sunset: negative if it was before. */
  nearest: number | null;
  /** Within `GRAY_MINUTES` of one: the gray line is there. */
  inGray: boolean;
}

export function gray(lat: number, lon: number, now: Date): Gray {
  const events = sunEvents(lat, lon, now);
  const t = now.getTime();
  const last = [...events].reverse().find((e) => e.at.getTime() <= t) ?? null;
  const next = events.find((e) => e.at.getTime() > t) ?? null;
  const dist = (e: SunEvent | null) => (e ? Math.round((e.at.getTime() - t) / MIN) : null);
  const [before, after] = [dist(last), dist(next)];
  const nearest =
    before == null ? after : after == null ? before : Math.abs(before) <= Math.abs(after) ? before : after;
  return {
    day: last ? last.kind === "sunrise" : next ? next.kind === "sunset" : null,
    last,
    next,
    nearest,
    inGray: nearest != null && Math.abs(nearest) <= GRAY_MINUTES,
  };
}

/** UTC clock time, e.g. "20:15Z". */
export function clockZ(d: Date): string {
  return `${String(d.getUTCHours()).padStart(2, "0")}:${String(d.getUTCMinutes()).padStart(2, "0")}Z`;
}

/** The part of a callsign that names the station: "VK2YI/P" and "W1AW/VK2" both give the longest part. */
function base(call: string): string {
  return call
    .toUpperCase()
    .split("/")
    .sort((a, b) => b.length - a.length)[0];
}

/** Whether a spot is of your own call, portable suffixes and prefixes ignored. */
export function isMyCall(spotCall: string, mine: string): boolean {
  const m = mine.trim();
  return !!m && base(spotCall) === base(m);
}

/** Signs of tiredness while operating, as VK Contest Analyzer's fatigue tracking has them: how long since the last
 * break, and whether the last hour, spent operating, went well under your usual rate. */
export interface Fatigue {
  /** Time on the air since the last break (a gap of `breakMin` or more), or since the first contact. */
  since: number;
  /** Contacts in the last 60 minutes. */
  lastHour: number;
  /** Minutes of the last hour spent operating. */
  onLastHour: number;
  /** Your rate an hour over your time on the air before the last hour; 0 until there are 2 hours of it. */
  usual: number;
  /** On the air most of the last hour (45 minutes or more), at under 60% of `usual`. */
  slow: boolean;
  /** Four hours or more without a break. */
  long: boolean;
}

/** Tiredness at `now`, from the contact times (ms, in order); null on a break or before the first contact. */
export function fatigue(times: number[], now: number, breakMin = 30): Fatigue | null {
  const limit = breakMin * MIN;
  const inside = times.filter((t) => t <= now);
  const last = inside.at(-1);
  if (last == null || now - last >= limit) return null;
  let first = inside.length - 1;
  while (first > 0 && inside[first] - inside[first - 1] < limit) first--;
  const since = now - inside[first];
  const hourAgo = now - 60 * MIN;
  const lastHour = inside.filter((t) => t > hourAgo).length;
  // Time operating in the last hour: the gaps shorter than a break, the part of each inside the hour, and the time
  // since the last contact.
  let on = 0;
  const marks = [...inside, now];
  for (let i = 1; i < marks.length; i++) {
    if (marks[i] - marks[i - 1] >= limit) continue;
    on += Math.max(0, marks[i] - Math.max(marks[i - 1], hourAgo));
  }
  const before = inside.filter((t) => t <= hourAgo);
  const earlier = onOff(before, hourAgo, breakMin).on;
  const usual = earlier >= 2 * 60 * MIN ? before.length / (earlier / (60 * MIN)) : 0;
  const onLastHour = Math.round(on / MIN);
  return {
    since,
    lastHour,
    onLastHour,
    usual,
    slow: usual > 0 && onLastHour >= 45 && lastHour < usual * 0.6,
    long: since >= 4 * 60 * MIN,
  };
}

/** Where a contest run in operating periods or time blocks is at `now`: the period or block you're in and the time left
 * in it, or, between periods, the next one and when it starts. Null for a contest without either, or outside it. */
export interface Period {
  kind: "session" | "block" | "break";
  /** 1-based, and how many there are. */
  index: number;
  count: number;
  /** When the period or block ends, or (on a break) when the next period starts (ms). */
  until: number;
}

export function periodAt(
  contest: { duration_minutes: number; blocks: { minutes: number } | null; sessions: { start_minute: number; minutes: number }[] },
  start: number,
  now: number,
): Period | null {
  const m = (now - start) / MIN;
  if (contest.sessions.length) {
    const list = [...contest.sessions].sort((a, b) => a.start_minute - b.start_minute);
    for (let i = 0; i < list.length; i++) {
      const s = list[i];
      if (m < s.start_minute) return i === 0 ? null : { kind: "break", index: i + 1, count: list.length, until: start + s.start_minute * MIN };
      if (m < s.start_minute + s.minutes) return { kind: "session", index: i + 1, count: list.length, until: start + (s.start_minute + s.minutes) * MIN };
    }
    return null;
  }
  if (contest.blocks && contest.blocks.minutes > 0 && m >= 0 && m < contest.duration_minutes) {
    const b = contest.blocks.minutes;
    const i = Math.floor(m / b);
    return { kind: "block", index: i + 1, count: Math.ceil(contest.duration_minutes / b), until: start + Math.min((i + 1) * b, contest.duration_minutes) * MIN };
  }
  return null;
}
