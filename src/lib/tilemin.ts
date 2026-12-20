/** How short a panel under the log can be made and still show what matters in it: down to the bottom of its first
 * element marked `data-keep` (the first row of gauges, Pace's chart), or its heading and a few lines. And how tall:
 * no taller than shows all of it, so there's no empty room (but for the DX cluster, whose spots fill what it's given). */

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

/** Room below a column's last panel: its own padding. */
const COLUMN_BELOW = 8;

/** The least height for the row under the log: every panel of each column, stacked, showing what matters in it. */
export function rowMin(row: HTMLElement): number {
  let most = PLAIN;
  for (const tile of row.querySelectorAll<HTMLElement>(".col > .tile")) {
    const keep = tile.querySelector<HTMLElement>("[data-keep]");
    const top = depth(row, tile) - tile.getBoundingClientRect().height;
    most = Math.max(most, (keep ? depth(row, keep) + BELOW : top + PLAIN) + COLUMN_BELOW);
  }
  return Math.ceil(most);
}

/** The most height for a panel (its `.tile`): all it shows, or no limit for one that fills what it's given. */
export function tileMax(tile: HTMLElement): number {
  const section = tile.querySelector<HTMLElement>(":scope > section");
  const last = section?.lastElementChild as HTMLElement | null;
  if (!section || !last || section.classList.contains("middle")) return Infinity;
  return Math.max(tileMin(tile), Math.ceil(depth(tile, last) + BELOW));
}

/** The most height for the row under the log: its tallest column, as its panels are now. */
export function rowMax(row: HTMLElement): number {
  let most = rowMin(row);
  for (const col of row.querySelectorAll<HTMLElement>(".col")) {
    const tiles = col.querySelectorAll<HTMLElement>(":scope > .tile");
    const last = tiles[tiles.length - 1];
    if (last) most = Math.max(most, depth(row, last) + COLUMN_BELOW);
  }
  return Math.ceil(most);
}

/** A height kept within its limits, where they're known. */
export function within(h: number, limits: { min: number; max: number } | undefined): number {
  return limits ? Math.max(limits.min, Math.min(limits.max, h)) : h;
}

/** Call `measure` whenever what's in `el` changes or it changes size (once a frame at most), until stopped: limits
 * that follow a panel's content as it loads. Changes inside `ignore` (the DX cluster, whose spots come all the time
 * and whose limits don't follow them) don't count. */
export function watch(el: HTMLElement, measure: () => void, ignore = '[data-tile="cluster"]'): () => void {
  let frame = 0;
  const soon = () => {
    if (!frame) frame = requestAnimationFrame(() => {
      frame = 0;
      measure();
    });
  };
  const inside = (n: Node) => (n instanceof Element ? n : n.parentElement)?.closest(ignore) != null;
  const mutations = new MutationObserver((records) => {
    if (records.some((r) => !inside(r.target))) soon();
  });
  mutations.observe(el, { childList: true, subtree: true, characterData: true });
  const sizes = new ResizeObserver(soon);
  sizes.observe(el);
  soon();
  return () => {
    mutations.disconnect();
    sizes.disconnect();
    cancelAnimationFrame(frame);
  };
}
