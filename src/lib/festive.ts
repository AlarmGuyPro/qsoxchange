// The festive season's touches: when it is, the greeting CW sends, where Santa is on Christmas Eve, and New Year's
// countdown and fireworks. Pure, so it can be tested on its own (`npm test`).

const HOUR = 3_600_000;

/** The festive season, by the computer's own calendar: 1 December to 6 January. */
export function inSeason(d = new Date()): boolean {
  return d.getMonth() === 11 || (d.getMonth() === 0 && d.getDate() <= 6);
}

/** What `{SEASON}` sends: MERRY XMAS up to Boxing Day, then HNY until 6 January, and nothing the rest of the year. */
export function seasonGreeting(d = new Date()): string {
  if (d.getMonth() === 11) return d.getDate() <= 26 ? "MERRY XMAS" : "HNY";
  return d.getMonth() === 0 && d.getDate() <= 6 ? "HNY" : "";
}

/** Santa on Christmas Eve: he follows midnight westward round the world, from the date line at 1200Z on the 24th to
 *  the date line again 24 hours later, wandering north and south as he goes. Null the rest of the year. */
export function santaAt(d = new Date()): { lon: number; lat: number; left: number } | null {
  const start = Date.UTC(d.getUTCFullYear(), 11, 24, 12);
  const h = (d.getTime() - start) / HOUR;
  if (h < 0 || h >= 24) return null;
  return { lon: 180 - h * 15, lat: 25 + 30 * Math.sin((h * Math.PI) / 4), left: 24 - h };
}

/** The next 0000Z on 1 January, while it's within a day; otherwise null. */
export function newYearUtc(d = new Date()): number | null {
  const at = Date.UTC(d.getUTCFullYear() + 1, 0, 1);
  return at - d.getTime() <= 24 * HOUR ? at : null;
}

/** Fireworks for a minute after midnight on New Year's Day: at 0000Z, and at midnight where you are. */
export function fireworksNow(d = new Date()): boolean {
  const local = new Date(d.getFullYear(), 0, 1).getTime();
  return [Date.UTC(d.getUTCFullYear(), 0, 1), local].some((at) => d.getTime() >= at && d.getTime() - at < 60_000);
}
