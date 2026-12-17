// Grid squares worked and confirmed, for the map's grid layer.

export const isSquare = (g: string) => /^[A-R]{2}\d{2}$/.test(g);

/** A locator's 4-character square, or "" if it doesn't have one. */
export const squareOf = (locator: string) => {
  const g = locator.trim().slice(0, 4).toUpperCase();
  return isSquare(g) ? g : "";
};

/** A square's south-west corner (longitude, latitude): each is 2° wide and 1° high. */
export function squareCorner(g: string): [number, number] {
  return [(g.charCodeAt(0) - 65) * 20 - 180 + Number(g[2]) * 2, (g.charCodeAt(1) - 65) * 10 - 90 + Number(g[3])];
}

/** The square a place is in. */
export function squareAt(lon: number, lat: number): string {
  const x = Math.min(359.999, Math.max(0, lon + 180));
  const y = Math.min(179.999, Math.max(0, lat + 90));
  return String.fromCharCode(65 + Math.floor(x / 20), 65 + Math.floor(y / 10)) + Math.floor((x % 20) / 2) + Math.floor(y % 10);
}

/** Each square's best, 1 worked or 2 confirmed, from rows of (square, band, confirmed), on one band if given. */
export function gridStatus(rows: Iterable<readonly [string, string, boolean]>, band: string | null): Map<string, 1 | 2> {
  const m = new Map<string, 1 | 2>();
  for (const [g, b, confirmed] of rows) {
    if (band && b !== band) continue;
    const st = confirmed ? 2 : 1;
    if ((m.get(g) ?? 0) < st) m.set(g, st);
  }
  return m;
}
