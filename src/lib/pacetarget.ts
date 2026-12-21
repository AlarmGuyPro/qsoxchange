// A target for a contest, and how you're going against it: the score or the QSOs you're aiming for, expected at each
// point along the other year's run (contests go faster some hours than others), or evenly without one; and an alarm
// once you've been well behind it for a while. Pure, so it can be tested on its own (`npm test`).
import type { ContestRun } from "./api.ts";
import { runAt } from "./replay.ts";

export interface Target {
  kind: "score" | "qsos";
  value: number;
}

/** How far behind (a fraction) and for how long (minutes) before the alarm. */
export const BEHIND = 0.1;
export const FOR_MINUTES = 30;

/** What the target expects by a minute of the contest. */
export function expectedAt(target: Target, minute: number, duration: number, shape?: ContestRun | null): number {
  const m = Math.max(0, Math.min(duration, minute));
  const end = shape ? runAt(shape, duration)[target.kind] : 0;
  const share = shape && end > 0 ? runAt(shape, m)[target.kind] / end : duration > 0 ? m / duration : 0;
  return target.value * share;
}

export interface TargetStatus {
  expected: number;
  /** Yours less the expected, and that as a fraction of the expected. */
  diff: number;
  share: number;
  /** Behind by more than BEHIND now, and FOR_MINUTES ago too. */
  alarm: boolean;
}

export function targetStatus(target: Target, mine: ContestRun | null, minute: number, duration: number, shape?: ContestRun | null): TargetStatus | null {
  if (!(target.value > 0) || minute <= 0) return null;
  const at = (m: number) => {
    const expected = expectedAt(target, m, duration, shape);
    const have = runAt(mine, m)[target.kind];
    return { expected, diff: have - expected, share: expected > 0 ? (have - expected) / expected : 0 };
  };
  const now = at(minute);
  const before = minute >= FOR_MINUTES ? at(minute - FOR_MINUTES) : null;
  return { ...now, alarm: now.share < -BEHIND && !!before && before.expected > 0 && before.share < -BEHIND };
}
