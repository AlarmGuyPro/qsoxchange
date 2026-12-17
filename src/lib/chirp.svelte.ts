// A chirp for new spots, made on the spot (no sound file), and whether it's on: kept on this computer, and shared by
// every window, so the cluster tile, a popped-out cluster and the alerts agree.
const KEY = "qsoxchange.cluster.chirp";

function saved(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

export const chirpSetting = $state({ on: saved() });

export function setChirp(on: boolean) {
  chirpSetting.on = on;
  try {
    localStorage.setItem(KEY, on ? "1" : "0");
  } catch {
    // Not kept: lasts until the app closes.
  }
}

// Another window turned it on or off.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === KEY) chirpSetting.on = e.newValue === "1";
  });
}

let ctx: AudioContext | null = null;
let lastAt = 0;

/** One rising note from `from` to `to` Hz, starting `at` seconds from now. */
function note(a: AudioContext, at: number, from: number, to: number, length: number, volume: number) {
  const t = a.currentTime + at;
  const osc = a.createOscillator();
  const gain = a.createGain();
  osc.type = "sine";
  osc.frequency.setValueAtTime(from, t);
  osc.frequency.exponentialRampToValueAtTime(to, t + length);
  gain.gain.setValueAtTime(0.0001, t);
  gain.gain.exponentialRampToValueAtTime(volume, t + 0.01);
  gain.gain.exponentialRampToValueAtTime(0.0001, t + length);
  osc.connect(gain).connect(a.destination);
  osc.start(t);
  osc.stop(t + length + 0.02);
}

/** A short chirp for a new spot; a brighter two-note one for a needed or chased station. A busy cluster gets one at
 * most every couple of seconds, and a needed one always sounds. Silent when turned off, unless `test`. */
export function chirp(kind: "spot" | "needed", test = false) {
  if (!chirpSetting.on && !test) return;
  const now = Date.now();
  if (kind === "spot" && now - lastAt < 2000 && !test) return;
  lastAt = now;
  try {
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") ctx.resume().catch(() => {});
    if (kind === "spot") note(ctx, 0, 1800, 2600, 0.09, 0.12);
    else {
      note(ctx, 0, 1400, 1900, 0.09, 0.16);
      note(ctx, 0.12, 1900, 2800, 0.12, 0.16);
    }
  } catch {
    // No sound here: the list and the alerts still show.
  }
}
