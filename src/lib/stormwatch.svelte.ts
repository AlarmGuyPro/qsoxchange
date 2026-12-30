// The storm watch: a thunderstorm or a strong gust coming at your position (the station's grid square on a computer,
// the phone's position in the field), looked for every 15 minutes while QSOXchange is open, and said before it
// arrives: a notification and a banner. From Open-Meteo's forecast in 15-minute steps (a forecast, not lightning
// seen). Its settings are kept on this device: Settings › Weather alerts.

import { api } from "$lib/api";
import { stormText, type StormKind } from "$lib/stormtext";

export type StormPrefs = {
  /** Watching at all. */
  on: boolean;
  /** Thunderstorms (with hail, said so). */
  storms: boolean;
  /** Gusts at or over `gustKmh`. */
  gusts: boolean;
  gustKmh: number;
  /** How far ahead to warn, in hours (1 to 6). */
  hours: number;
};

const KEY = "qsoxchange.stormwatch";
export const STORM_DEFAULTS: StormPrefs = { on: true, storms: true, gusts: true, gustKmh: 60, hours: 2 };
/** How often it looks, while QSOXchange is open. */
export const STORM_EVERY_MS = 15 * 60_000;

function load(): StormPrefs {
  try {
    return { ...STORM_DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return { ...STORM_DEFAULTS };
  }
}

export const stormPrefs = $state<StormPrefs>(load());

export function saveStormPrefs() {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(stormPrefs)));
  } catch {
    // Not kept: they last until QSOXchange closes.
  }
}

export type StormAlert = { kind: StormKind; at: number; text: string };

/** What the watch last found and said, for the banner and Settings. */
export const storm = $state<{ alerts: StormAlert[]; checked: number | null; where: string; error: string }>({
  alerts: [],
  checked: null,
  where: "",
  error: "",
});

/** Each warning is said once (a storm, by the hour it's due), and again if it's come within half an hour since. */
const said = new Set<string>();

/** Look at `lat`, `lon` (called `where`, as "your QTH" or a park) and return what's newly worth a notification. */
export async function checkStorms(lat: number, lon: number, where: string): Promise<StormAlert[]> {
  if (!stormPrefs.on || (!stormPrefs.storms && !stormPrefs.gusts)) {
    storm.alerts = [];
    return [];
  }
  try {
    const w = await api.weatherWatch(lat, lon, stormPrefs.hours, stormPrefs.gusts ? stormPrefs.gustKmh : 1e9);
    const now = Date.now();
    const alerts: StormAlert[] = [];
    if (stormPrefs.storms && w.storm) alerts.push({ kind: "storm", at: w.storm.at * 1000, text: stormText("storm", w.storm.at * 1000, w.storm.value, where, now) });
    if (stormPrefs.gusts && w.gust) alerts.push({ kind: "gust", at: w.gust.at * 1000, text: stormText("gust", w.gust.at * 1000, w.gust.value, where, now) });
    storm.alerts = alerts;
    storm.checked = now;
    storm.where = where;
    storm.error = "";
    return alerts.filter((a) => {
      const soon = a.at - now <= 30 * 60_000;
      const key = `${a.kind}|${Math.round(a.at / 3_600_000)}|${soon ? "soon" : ""}`;
      if (said.has(key)) return false;
      said.add(key);
      return true;
    });
  } catch (e) {
    storm.error = String(e);
    return [];
  }
}
