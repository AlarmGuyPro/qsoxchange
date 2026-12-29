// The version someone chose to skip, kept on this computer: the quiet checks (at startup and every few hours) don't
// offer it again, and the next version is offered as usual. A check from About still shows it.

const KEY = "qsoxchange.update.skipped";

/** Where the skipped version is kept: this computer's storage, or none (it's then not remembered). */
export interface SkipStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

function store(): SkipStore | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** The version skipped, or "" for none. */
export function skippedVersion(s: SkipStore | null = store()): string {
  try {
    return s?.getItem(KEY) ?? "";
  } catch {
    return "";
  }
}

/** Skip `version`: the quiet checks won't offer it again. */
export function skipVersion(version: string, s: SkipStore | null = store()) {
  try {
    s?.setItem(KEY, version);
  } catch {
    // Not kept: it's offered again at the next start.
  }
}

/** Whether a version found by a quiet check is offered: any but the one skipped. */
export function offered(version: string, skipped: string): boolean {
  return !!version && version !== skipped;
}

/** Whether a quiet check leaves alone a version it passes over (the one skipped) that's shown already, because About's
 * Check for updates found it: its Update button stays, rather than going again at the next quiet check. */
export function stillShown(quiet: boolean, version: string, skipped: string, shown: string | undefined): boolean {
  return quiet && !!version && !offered(version, skipped) && shown === version;
}

/** Whether version `a` (26.12.46) is newer than `b` (26.12.45), part by part as numbers. */
export function isNewer(a: string, b: string): boolean {
  const pa = a.replace(/^v/, "").split(".").map((n) => parseInt(n, 10) || 0);
  const pb = b.replace(/^v/, "").split(".").map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return d > 0;
  }
  return false;
}
