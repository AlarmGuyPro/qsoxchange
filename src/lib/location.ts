import { api } from "$lib/api";

/** Where a position came from, in the order they're tried. */
export type LocationSource = "device" | "gps" | "last" | "park";

export interface Located {
  latitude: number;
  longitude: number;
  /** 6-character grid locator. */
  locator: string;
  source: LocationSource;
  /** Shown beside the grid: where it came from. */
  label: string;
  /** Not where you are, only near it (a park's listed position): check it. */
  approximate: boolean;
  /** How close the position is, in metres, where the source says (a computer placing itself by Wi-Fi or its
   * internet address can be kilometres out). */
  accuracyM?: number;
}

const LAST_KEY = "qsoxchange.lastPosition";

/** The last look found location turned off for QSOXchange in the system settings. */
export let denied = false;
/** How long a last known position is trusted. */
const LAST_FOR_MS = 3 * 60 * 60 * 1000;

/** The device's own location: a phone or tablet's GPS, or a computer's location service. Null if there's none, it's
 * refused, or it takes too long (a computer with no GPS finds itself by Wi-Fi, which needs the internet). */
function deviceLocation(timeoutMs: number): Promise<{ latitude: number; longitude: number; accuracyM: number } | null> {
  const geo = typeof navigator !== "undefined" ? navigator.geolocation : undefined;
  if (!geo) return Promise.resolve(null);
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), timeoutMs + 500);
    try {
      geo.getCurrentPosition(
        (p) => {
          clearTimeout(timer);
          resolve({ latitude: p.coords.latitude, longitude: p.coords.longitude, accuracyM: p.coords.accuracy });
        },
        () => {
          clearTimeout(timer);
          resolve(null);
        },
        { enableHighAccuracy: true, timeout: timeoutMs, maximumAge: 10 * 60 * 1000 },
      );
    } catch {
      clearTimeout(timer);
      resolve(null);
    }
  });
}

function remember(latitude: number, longitude: number, locator: string) {
  try {
    localStorage.setItem(LAST_KEY, JSON.stringify({ latitude, longitude, locator, at: Date.now() }));
  } catch {
    /* No storage: nothing to remember. */
  }
}

function lastKnown(): { latitude: number; longitude: number; locator: string; at: number } | null {
  try {
    const v = JSON.parse(localStorage.getItem(LAST_KEY) ?? "null");
    return v && Date.now() - v.at < LAST_FOR_MS ? v : null;
  } catch {
    return null;
  }
}

function ago(ms: number): string {
  const min = Math.round(ms / 60000);
  return min < 60 ? `${min} min ago` : `${Math.floor(min / 60)} h ${min % 60} min ago`;
}

/**
 * Where the station is, with no setup: the first of these that answers.
 * 1. The device's own location (a phone's GPS, a computer's location service).
 * 2. A GPS plugged in by USB or paired by Bluetooth.
 * 3. (The radio's own GPS, over CAT: when QSOXchange talks to the radio directly.)
 * 4. The last known position, if it's recent.
 * 5. The listed position of the park you're activating, if one's given: near you, not exactly where you are.
 */
export async function locate(parks: string[] = []): Promise<Located | null> {
  denied = false;
  // The computer's own location service, asked directly: Core Location on a Mac, Windows' location service, GeoClue
  // on Linux. None of the web views passes the page's own request on to it.
  const native = await api.deviceLocation().catch(() => ({ kind: "none" }) as const);
  if (native.kind === "fix") {
    const locator = await api.locatorOf(native.latitude, native.longitude).catch(() => null);
    if (locator) {
      remember(native.latitude, native.longitude, locator);
      return {
        latitude: native.latitude,
        longitude: native.longitude,
        accuracyM: native.accuracy_m,
        locator,
        source: "device",
        label: "from this computer's location",
        approximate: false,
      };
    }
  }
  if (native.kind === "denied") denied = true;
  const here = native.kind === "none" ? await deviceLocation(6000) : null;
  if (here) {
    const locator = await api.locatorOf(here.latitude, here.longitude).catch(() => null);
    if (locator) {
      remember(here.latitude, here.longitude, locator);
      return { ...here, locator, source: "device", label: "from this device's location", approximate: false };
    }
  }
  const gps = await api.gpsFix().catch(() => null);
  if (gps) {
    remember(gps.latitude, gps.longitude, gps.locator);
    return { ...gps, source: "gps", label: `from the GPS (${gps.port.replace(/^.*\//, "")})`, approximate: false };
  }
  const last = lastKnown();
  if (last) {
    return { ...last, source: "last", label: `from your last known position, ${ago(Date.now() - last.at)}`, approximate: false };
  }
  return parks.length ? fromParks(parks) : null;
}

/** The listed position of the first park that has one: from the park list kept on this computer, or looked up
 * online (and kept, with its map) when it isn't there yet. */
export async function fromParks(parks: string[]): Promise<Located | null> {
  let infos = await api.parkLookup(parks).catch(() => []);
  if (!infos.some((i) => i?.latitude != null)) {
    await api.parkPrepare(parks).catch(() => null);
    infos = await api.parkLookup(parks).catch(() => []);
  }
  for (const [i, info] of infos.entries()) {
    if (info?.latitude == null || info.longitude == null) continue;
    const locator = await api.locatorOf(info.latitude, info.longitude).catch(() => null);
    if (locator) {
      return {
        latitude: info.latitude,
        longitude: info.longitude,
        locator,
        source: "park",
        label: `from ${parks[i]}'s listed position: check it, a park can cover several squares`,
        approximate: true,
      };
    }
  }
  return null;
}
