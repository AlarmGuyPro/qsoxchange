// Commands typed in the field view's call box, instead of a call: quicker with one thumb than reaching for the band
// and mode buttons. Several can go in one line ("14.074 FT8"). A call is never one of these: every call has a digit
// with letters after it, and none of these do (FT8 ends in its digit, 20M has nothing but the M).
//
//   20m, 2m, 70cm          the band (one the log takes)
//   CW, SSB, FT8           the mode (one the log takes)
//   14.074, 7144, 14285.5  the frequency (kHz or MHz), and its band; .247 changes only what's after the MHz
//   1432Z, @1432, 14:32    the next contact's time (UTC, today; the day before if that's still to come)
//   -5m, -1h, -90          the next contact's time, that long ago (minutes, unless it ends in h)
//   NOW                    the next contact's time back to now
//   1.2G, 2.3G, 10G        a band above 1 GHz by its frequency (23cm, 13cm, 3cm), as the log takes it
//   5W, 100W, 0.5W         the power, from the next contact on (kept with each, as TX_PWR)
//   OP/VK2ABC              the operator, from the next contact on (a shared activation); OP alone, back to you
//   SPOT [comment]         spot yourself (SPOTME and SPME too); QRT spots you as gone
//   QRV, QSY, QRX [mins]   spot yourself as on the air, as moved (to the frequency now), or as back in a while
//   TODO text              a reminder for this activation, listed until it's ticked off
//   WEATHER                the weather where you are: now, and the next six hours' rain and storms
//   NOTE text              the text added to the last contact's comment (NOTES too)
//   LIGHT, DARK            the light theme (for bright sun) or the dark one
//   BIGGER, SMALLER        everything a size bigger or smaller
//   UNDO                   take out the last contact
//   SHARE                  the log's files (a park's upload files, and ADIF) to another app
//   ? or HELP              these, on screen

import { bandOfKhz, parseFreqKhz } from "./bands.ts";

export type FieldCommand =
  | { kind: "band"; band: string }
  | { kind: "mode"; mode: string }
  | { kind: "freq"; khz: number; band: string }
  | { kind: "time"; time: string }
  | { kind: "now" }
  | { kind: "power"; watts: number }
  | { kind: "operator"; call: string }
  | { kind: "spot"; comment: string }
  | { kind: "todo"; text: string }
  | { kind: "weather" }
  | { kind: "note"; text: string }
  | { kind: "theme"; mode: "light" | "dark" }
  | { kind: "size"; step: 1 | -1 }
  | { kind: "undo" }
  | { kind: "share" }
  | { kind: "help" };

export interface FieldContext {
  /** The bands and modes the log takes. */
  bands: string[];
  modes: string[];
  /** The frequency now, for ".247". */
  freqKhz: number | null;
  now: Date;
}

/** What the commands are, for the help shown on screen. */
export const FIELD_HELP: [string, string][] = [
  ["20m  ·  CW  ·  FT8", "Band or mode"],
  ["14.074  ·  7144", "Frequency (and its band)"],
  [".247", "Only the kHz: 14.285 → 14.247"],
  ["1432Z  ·  -5m  ·  NOW", "The next contact's time"],
  ["SPOT  ·  SPOT QRP 5W", "Spot yourself, with a comment"],
  ["QRT", "Spot yourself as gone"],
  ["QRV  ·  QSY  ·  QRX 10", "Spot yourself: on air, moved, back in 10"],
  ["5W  ·  100W", "The power, from the next contact"],
  ["OP/VK2ABC  ·  OP", "Another operator, or back to you"],
  ["TODO photo the sign", "A reminder for this activation"],
  ["WEATHER", "Now, and rain or storms coming"],
  ["1.2G  ·  10G", "A band above 1 GHz"],
  ["NOTE QSB, big pileup", "A note on the last contact"],
  ["VK3ABC,ZL1XYZ", "Several calls, logged at once"],
  ["VK3ABC + space", "On to the reports"],
  ["LIGHT  ·  DARK", "Light screen for bright sun, or dark"],
  ["BIGGER  ·  SMALLER", "Everything a size bigger or smaller"],
  ["UNDO", "Take out the last contact"],
  ["SHARE", "Send the log's files (to upload them)"],
];

/** A time of day typed for the next contact: today in UTC, or yesterday if that's more than a minute away still. */
function timeOfDay(h: number, m: number, now: Date): string | null {
  if (h > 23 || m > 59) return null;
  const at = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate(), h, m));
  if (at.getTime() - now.getTime() > 60_000) at.setUTCDate(at.getUTCDate() - 1);
  return at.toISOString();
}

/** The bands above 1 GHz, by their frequency (1.2G) as well as their length. */
const GIG_BANDS: Record<string, string> = {
  "1.2": "23cm",
  "2.3": "13cm",
  "2.4": "13cm",
  "3.4": "9cm",
  "5.7": "6cm",
  "10": "3cm",
  "24": "1.25cm",
  "47": "6mm",
  "76": "4mm",
};

function one(token: string, ctx: FieldContext): FieldCommand | null {
  const t = token.toUpperCase();
  const gig = /^(\d{1,2}(?:\.\d)?)G(?:HZ)?$/.exec(t);
  if (gig) {
    // A log names these bands one way or the other: 1.2G (as Cabrillo does) or 23cm (as ADIF does).
    const b = ctx.bands.find((x) => x.toUpperCase() === `${gig[1]}G` || x.toLowerCase() === GIG_BANDS[gig[1]]);
    return b ? { kind: "band", band: b } : null;
  }
  // The power: 5W, 100W, 0.5W (up to the legal limit and then some, for a typo's sake no more).
  const w = /^(\d{1,4}(?:\.\d{1,2})?)W$/.exec(t);
  if (w) {
    const watts = Number(w[1]);
    return watts > 0 && watts <= 2000 ? { kind: "power", watts } : null;
  }
  const band = ctx.bands.find((b) => b.toUpperCase() === t);
  if (band) return { kind: "band", band };
  const mode = ctx.modes.find((m) => m.toUpperCase() === t);
  if (mode) return { kind: "mode", mode };
  if (t === "NOW") return { kind: "now" };
  // A time: 1432Z, @1432, 14:32 (UTC).
  const hm = /^@?(\d{1,2}):?(\d{2})Z?$/.exec(t);
  if (hm && (t.startsWith("@") || t.endsWith("Z") || t.includes(":"))) {
    const time = timeOfDay(Number(hm[1]), Number(hm[2]), ctx.now);
    return time ? { kind: "time", time } : null;
  }
  // That long ago: -5m, -1h, -90 (minutes).
  const ago = /^-(\d{1,4})(M|MIN|H)?$/.exec(t);
  if (ago) {
    const minutes = Number(ago[1]) * (ago[2] === "H" ? 60 : 1);
    if (minutes > 0 && minutes <= 48 * 60) return { kind: "time", time: new Date(ctx.now.getTime() - minutes * 60_000).toISOString() };
    return null;
  }
  // Only the part after the MHz: .247 at 14.285 is 14.247.
  if (/^[.,]\d{1,4}$/.test(t)) {
    if (ctx.freqKhz == null) return null;
    const khz = Math.floor(ctx.freqKhz / 1000) * 1000 + Math.round(Number(`0.${t.slice(1)}`) * 10000) / 10;
    const b = bandOfKhz(khz);
    return b && ctx.bands.includes(b) ? { kind: "freq", khz, band: b } : null;
  }
  // A frequency in a band the log takes: anything else (599, a serial) isn't one.
  const khz = parseFreqKhz(t);
  if (khz != null) {
    const b = bandOfKhz(khz);
    return b && ctx.bands.includes(b) ? { kind: "freq", khz, band: b } : null;
  }
  return null;
}

/** The commands in what was typed, or null if it isn't commands (a call, most likely). */
export function parseFieldCommand(text: string, ctx: FieldContext): FieldCommand[] | null {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return null;
  const first = words[0].toUpperCase();
  if (["SPOT", "SPOTME", "SPME"].includes(first)) return [{ kind: "spot", comment: words.slice(1).join(" ") }];
  if (first === "QRT" && words.length === 1) return [{ kind: "spot", comment: "QRT" }];
  // QRV (on the air), QSY (moved: to the frequency on the card), QRX 10 (back in ten minutes), each with a comment too.
  if (first === "QRV" || first === "QSY") return [{ kind: "spot", comment: [first, ...words.slice(1)].join(" ") }];
  if (first === "QRX") {
    const mins = /^\d{1,3}$/.test(words[1] ?? "") ? words[1] : "";
    const rest = words.slice(mins ? 2 : 1).join(" ");
    return [{ kind: "spot", comment: [mins ? `QRX ${mins} min` : "QRX", rest].filter(Boolean).join(", ") }];
  }
  // OP/VK2ABC (OP.VK2ABC as typed with the full stop for the slash), or OP alone: back to the station's own call.
  const op = /^(?:OP|OPER)[/.]([A-Z0-9/]{3,})$/.exec(first);
  if (op && words.length === 1) return [{ kind: "operator", call: op[1] }];
  if ((first === "OP" || first === "OPER") && words.length === 1) return [{ kind: "operator", call: "" }];
  if (first === "TODO" && words.length > 1) return [{ kind: "todo", text: words.slice(1).join(" ") }];
  if (first === "WEATHER" && words.length === 1) return [{ kind: "weather" }];
  if ((first === "NOTE" || first === "NOTES") && words.length > 1) return [{ kind: "note", text: words.slice(1).join(" ") }];
  if (first === "UNDO" && words.length === 1) return [{ kind: "undo" }];
  if ((first === "BIGGER" || first === "SMALLER") && words.length === 1) return [{ kind: "size", step: first === "BIGGER" ? 1 : -1 }];
  if ((first === "LIGHT" || first === "DARK") && words.length === 1) return [{ kind: "theme", mode: first === "LIGHT" ? "light" : "dark" }];
  if (first === "SHARE" && words.length === 1) return [{ kind: "share" }];
  if ((first === "?" || first === "HELP") && words.length === 1) return [{ kind: "help" }];
  const out: FieldCommand[] = [];
  for (const w of words) {
    const c = one(w, ctx);
    if (!c) return null;
    out.push(c);
  }
  return out;
}

const hhmm = (iso: string) => `${iso.slice(11, 16)}Z`;
const mhz = (khz: number) => (khz / 1000).toFixed(khz % 1 ? 4 : 3);

/** What the commands will do, said before they're applied (and after, as the notice). */
export function describeFieldCommands(cmds: FieldCommand[], now = new Date()): string {
  return cmds
    .map((c) => {
      switch (c.kind) {
        case "band":
          return c.band;
        case "mode":
          return c.mode;
        case "freq":
          return `${mhz(c.khz)} MHz (${c.band})`;
        case "time":
          return `next contact at ${hhmm(c.time)}${c.time.slice(0, 10) !== now.toISOString().slice(0, 10) ? ` on ${c.time.slice(0, 10)}` : ""}`;
        case "now":
          return "next contact at the time it's logged";
        case "spot":
          return c.comment ? `spot yourself: “${c.comment}”` : "spot yourself";
        case "power":
          return `${c.watts} W`;
        case "operator":
          return c.call ? `operator ${c.call}` : "operator back to you";
        case "todo":
          return `reminder: “${c.text}”`;
        case "weather":
          return "the weather here";
        case "note":
          return `note on the last contact: “${c.text}”`;
        case "undo":
          return "take out the last contact";
        case "size":
          return c.step > 0 ? "everything a size bigger" : "everything a size smaller";
        case "theme":
          return c.mode === "light" ? "the light screen, for bright sun" : "the dark screen";
        case "share":
          return "share the log's files";
        case "help":
          return "show the commands";
      }
    })
    .join(", ");
}

// A prefix (VK, W, 2E, 3D, E7), its district's digits, and the suffix's letters; /P and the like after, a country's
// prefix before (VK/ZL1ABC). So 20M is a band, not a call, and VK5IRJIBBERISH isn't one.
const CALL = /^(?:[A-Z0-9]{1,4}\/)?(?:[A-Z]{1,2}|\d[A-Z]{1,2}|[A-Z]\d)\d{1,4}[A-Z]{1,4}(?:\/[A-Z0-9]{1,4})?$/;

/** Whether `text` has a callsign's shape. A special one that doesn't (a long special-event suffix) can still be logged:
 * the field view asks once. */
export const looksLikeCall = (text: string) => CALL.test(text.trim().toUpperCase());

/** The call, when a space has just been typed after one: Space goes on to the reports, as Tab does with a keyboard.
 * Null for anything else, as commands have spaces in them (SPOT QRP 5W, 14.074 CW, OP/VK2ABC). */
export function callThenSpace(text: string, ctx: FieldContext): string | null {
  const call = text.trim();
  return /\s$/.test(text) && looksLikeCall(call) && !parseFieldCommand(call, ctx) ? call : null;
}

/** Several calls typed at once, with commas (VK3ABC,ZL1XYZ): each one, or null if it isn't that. Each must look like a
 * call. */
export function multipleCalls(text: string): string[] | null {
  const parts = text.split(",").map((p) => p.trim().toUpperCase());
  if (parts.length < 2) return null;
  const calls = parts.filter(Boolean);
  return calls.length >= 2 && calls.every((c) => CALL.test(c)) ? calls : null;
}
