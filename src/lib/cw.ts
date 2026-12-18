import { seasonGreeting } from "./festive.ts";
// CW messages as they go out: the macros filled in, and the serial number with its leading zeros and cut
// numbers. Pure, so it can be tested on its own (`npm test`).

/** A serial number's leading zeros in CW, as N1MM has them: 007 as TT7, OO7, 007 or 7. */
export type LeadingZeros = "t" | "o" | "zero" | "drop";
/** A serial number's other digits as cut numbers: none, 0 and 9 (T, N), or all (1 A, 5 E, 7 G, 8 D, 9 N, 0 T). */
export type CutNumbers = "none" | "zero_nine" | "all";

/** What the CW macros stand for, from the entry line. */
export interface CwMacros {
  /** My callsign: `*`. */
  mycall: string;
  /** The call on the entry line: `!`. */
  call: string;
  /** The serial number to send: `#`. */
  nr: string;
  /** The exchange sent, as the entry line shows it: `{EXCH}`. */
  exch: string;
  /** In a park log, your park or parks as sent ("AU 1961"): `{PARK}`. */
  park?: string;
}

const CUT_ALL: Record<string, string> = { "1": "A", "5": "E", "7": "G", "8": "D", "9": "N", "0": "T" };

/** A serial number as it's sent in CW: its leading zeros, and its other digits cut as chosen. All zeros (000)
 * keeps one, so there's something to send. */
export function cwNumber(nr: string, numbers: { leading_zeros?: LeadingZeros; cut_numbers?: CutNumbers } = {}): string {
  const m = /^(0*)(\d*)$/.exec(nr);
  if (!m) return nr;
  let [, zeros, rest] = m;
  if (!rest) [zeros, rest] = [zeros.slice(1), "0"];
  const lead = { t: "T", o: "O", zero: "0", drop: "" }[numbers.leading_zeros ?? "t"];
  const cut = numbers.cut_numbers ?? "none";
  const body = [...rest].map((d) => (cut === "all" ? (CUT_ALL[d] ?? d) : cut === "zero_nine" && (d === "0" || d === "9") ? CUT_ALL[d] : d)).join("");
  return lead.repeat(zeros.length) + body;
}

/**
 * A CW message with its macros filled in, as N1MM has them: `*` my call, `!` the call on the
 * entry line, `#` the serial number, `{EXCH}` the exchange sent. `{MYCALL}`, `{CALL}` and
 * `{NR}` are the same as `*`, `!` and `#`, and `{SEASON}` is the season's greeting (MERRY XMAS, then HNY; nothing
 * outside the festive season). A report of 599 is sent as 5NN, as is usual, and the serial number
 * (in `{EXCH}` too) with its leading zeros and cut numbers as `numbers` says (leading zeros as T if it says nothing).
 */
export function expandCw(text: string, m: CwMacros, numbers: { leading_zeros?: LeadingZeros; cut_numbers?: CutNumbers } = {}): string {
  const nr = /^\d+$/.test(m.nr) ? cwNumber(m.nr, numbers) : m.nr;
  // The serial number where it stands in the exchange as a word of its own (59 001), not inside another (a zone).
  const exch = (s: string) =>
    s.replace(/\b599\b/g, "5NN").replace(/\b\d+\b/g, (w) => (m.nr && w === m.nr ? nr : w));
  return text
    .replace(/\{EXCH\}/gi, () => exch(m.exch))
    .replace(/\{MYCALL\}/gi, () => m.mycall)
    .replace(/\{CALL\}/gi, () => m.call)
    .replace(/\{NR\}/gi, () => nr)
    .replace(/\{PARK\}/gi, () => m.park ?? "")
    .replace(/\{SEASON\}/gi, () => seasonGreeting())
    .replace(/[*!#]/g, (c) => (c === "*" ? m.mycall : c === "!" ? m.call : nr))
    .replace(/\s+/g, " ")
    .trim()
    .toUpperCase();
}
