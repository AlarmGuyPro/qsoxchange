/** How short a panel under the log can be made and still show what matters in it: down to the bottom of its first
 * element marked `data-keep` (the first row of gauges, Pace's chart), or its heading and a few lines. */

/** How far down `container` the bottom of `el` sits, as if nothing between them were scrolled. */
function depth(container: HTMLElement, el: HTMLElement): number {
  let d = el.getBoundingClientRect().bottom - container.getBoundingClientRect().top;
  for (let p = el.parentElement; p && p !== container; p = p.parentElement) d += p.scrollTop;
  return d;
}

/** Room below what's kept: the panel's own padding and border. */
const BELOW = 14;
/** A panel without anything marked: its heading and a few lines. */
const PLAIN = 120;

/** The least height for a panel (its `.tile`). */
export function tileMin(tile: HTMLElement): number {
  const keep = tile.querySelector<HTMLElement>("[data-keep]");
  return Math.ceil(keep ? depth(tile, keep) + BELOW : PLAIN);
}

/** The least height for the row under the log: the top panel of each column at its least. */
export function rowMin(row: HTMLElement): number {
  let most = PLAIN;
  for (const tile of row.querySelectorAll<HTMLElement>(".col > .tile:first-of-type")) {
    const keep = tile.querySelector<HTMLElement>("[data-keep]");
    const top = depth(row, tile) - tile.getBoundingClientRect().height;
    most = Math.max(most, keep ? depth(row, keep) + BELOW : top + PLAIN);
  }
  return Math.ceil(most);
}
