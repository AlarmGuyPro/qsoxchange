// How far an activation is from counting, for the field view's header: the contacts still to make (or, for SiOTA, one
// on HF), by each program's rule, as the activation's pane counts them (ActivationPanel, SummitPanel).
//
//   POTA      10 contacts in the UTC day
//   WWFF      10 for VKFF (44 elsewhere), over the log
//   AUSParks  10, over every visit (in every log)
//   SiOTA     3, one of them on HF (160 m to 10 m), over every visit
//   SOTA      4 different stations in the UTC day
//
// With several references (a two-fer or more), it's the one with the most to go: done when all of them are.

import { isAusParks, isSiota, isWwff, parkRefs } from "./exchange.ts";
import { SOTA_NEEDED, summitProgress } from "./summit.ts";

export interface CountedContact {
  time: string;
  call: string;
  band: string;
  sent_exch: string;
  rcvd_exch: string;
  dupe?: boolean;
}

export interface Countdown {
  /** Contacts still to make, for the reference with the most to go. */
  left: number;
  /** All counted but SiOTA's one on HF. */
  hf: boolean;
  /** Every reference counted. */
  done: boolean;
  /** Each reference's count and need, for a title. */
  each: { ref: string; have: number; need: number }[];
}

const HF = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m"];

/** The countdown for a park log's references (`kind` "pota") or a summit log's (`kind` "sota"), on UTC day `day`.
 * `totals` are AUSParks' and SiOTA's contacts across every log, by reference, where known. */
export function countdown(kind: "pota" | "sota", refs: string[], qsos: CountedContact[], day: string, totals: Record<string, number> = {}): Countdown | null {
  const counted = qsos.filter((q) => !q.dupe);
  let each: { ref: string; have: number; need: number; hf: boolean }[];
  if (kind === "sota") {
    const ref = refs[0];
    if (!ref) return null;
    const p = summitProgress(counted, day).find((s) => s.summit === ref.toUpperCase());
    each = [{ ref, have: p?.stations ?? 0, need: SOTA_NEEDED, hf: true }];
  } else {
    if (!refs.length) return null;
    const from = (ref: string) => counted.filter((q) => parkRefs(q.sent_exch).includes(ref));
    each = refs.map((ref) => {
      const mine = from(ref);
      if (isSiota(ref)) return { ref, have: Math.max(mine.length, totals[ref] ?? 0), need: 3, hf: mine.some((q) => HF.includes(q.band)) };
      if (isAusParks(ref)) return { ref, have: Math.max(mine.length, totals[ref] ?? 0), need: 10, hf: true };
      if (isWwff(ref)) return { ref, have: mine.length, need: ref.startsWith("VKFF-") ? 10 : 44, hf: true };
      return { ref, have: mine.filter((q) => q.time.startsWith(day)).length, need: 10, hf: true };
    });
  }
  const left = Math.max(0, ...each.map((e) => e.need - e.have));
  const hf = left === 0 && each.some((e) => !e.hf);
  return { left, hf, done: left === 0 && !hf, each: each.map(({ ref, have, need }) => ({ ref, have, need })) };
}
