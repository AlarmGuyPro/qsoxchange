// A storm watch warning in words: what's coming, where, and when.

export type StormKind = "storm" | "gust";

/** "⚡ Thunderstorm expected at your QTH around 15:30 (in 40 min): time to disconnect the antenna". `at` and `now` in
 * ms; `value` is a storm's WMO code (96 and 99 bring hail) or a gust's km/h. */
export function stormText(kind: StormKind, at: number, value: number, where: string, now: number): string {
  const mins = Math.round((at - now) / 60_000);
  const clock = new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const when = mins <= 15 ? "now" : `around ${clock} (in ${mins < 90 ? `${mins} min` : `${Math.round(mins / 60)} h`})`;
  if (kind === "storm") {
    const hail = value >= 96 ? " with hail" : "";
    return `⚡ Thunderstorm${hail} expected at ${where} ${when}: time to disconnect the antenna`;
  }
  return `💨 Gusts of ${Math.round(value)} km/h expected at ${where} ${when}: check the antenna and mast`;
}
