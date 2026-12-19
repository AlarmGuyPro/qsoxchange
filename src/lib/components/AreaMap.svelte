<script lang="ts">
  import { api, type ParkMap } from "$lib/api";

  /** Where you are, in a new park log: a map with your position, how close it is, and the parks near you to click.
   * The tiles are kept on this computer once fetched, so it shows offline afterwards; the first time needs the
   * internet, and without it nothing is shown. */
  let {
    latitude,
    longitude,
    accuracyM = 0,
    parks = [],
    onpick,
  }: {
    latitude: number;
    longitude: number;
    accuracyM?: number;
    parks?: { reference: string; name: string; latitude: number | null; longitude: number | null }[];
    onpick?: (reference: string) => void;
  } = $props();

  /** The area map's zoom (parks::AREA_ZOOM): 3 × 3 tiles of 256 px. */
  const ZOOM = 11;
  const SPAN = 768;

  let map = $state<ParkMap | null>(null);
  let seq = 0;
  $effect(() => {
    const at = [latitude, longitude] as const;
    const mine = ++seq;
    api
      .areaMap(...at)
      .then((m) => mine === seq && (map = m))
      .catch(() => mine === seq && (map = null));
  });

  /** A position in the world's pixels at ZOOM (Web Mercator, as the tiles are). */
  function world(lat: number, lon: number): [number, number] {
    const n = 256 * 2 ** ZOOM;
    const s = Math.sin((lat * Math.PI) / 180);
    return [((lon + 180) / 360) * n, (0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI)) * n];
  }
  /** Where a position falls on the map, as fractions of its width and height: you're at (map.x, map.y). */
  function place(lat: number, lon: number): [number, number] | null {
    if (!map) return null;
    const [cx, cy] = world(latitude, longitude);
    const [px, py] = world(lat, lon);
    const x = map.x + (px - cx) / SPAN;
    const y = map.y + (py - cy) / SPAN;
    return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? [x, y] : null;
  }
  /** How close the position is, as a circle: its radius as a fraction of the map's width. */
  let ring = $derived.by(() => {
    if (!accuracyM) return 0;
    const metresPerPixel = (156543.03392 * Math.cos((latitude * Math.PI) / 180)) / 2 ** ZOOM;
    return Math.min(accuracyM / metresPerPixel / SPAN, 1.5);
  });
  let pins = $derived(
    parks.flatMap((p) => {
      const at = p.latitude != null && p.longitude != null ? place(p.latitude, p.longitude) : null;
      return at ? [{ ...p, x: at[0], y: at[1] }] : [];
    }),
  );
</script>

{#if map}
  <div class="area" role="img" aria-label="Map of where you are and the parks near you">
    {#each map.tiles as t (`${t.col},${t.row}`)}
      <img src="data:image/png;base64,{t.png}" alt="" style:left="{(t.col * 100) / 3}%" style:top="{(t.row * 100) / 3}%" />
    {/each}
    {#if ring > 0.004}
      <span
        class="ring"
        style:left="{map.x * 100}%"
        style:top="{map.y * 100}%"
        style:width="{ring * 200}%"
        style:height="{ring * 200}%"
        title="Where this computer thinks it is: within about {accuracyM >= 1000 ? `${Math.round(accuracyM / 1000)} km` : `${Math.round(accuracyM)} m`}"
      ></span>
    {/if}
    {#each pins as p (p.reference)}
      <button
        type="button"
        class="park"
        style:left="{p.x * 100}%"
        style:top="{p.y * 100}%"
        title="{p.reference} {p.name}: click to make it your park"
        aria-label="{p.reference} {p.name}"
        onclick={() => onpick?.(p.reference)}
      ></button>
    {/each}
    <span class="you" style:left="{map.x * 100}%" style:top="{map.y * 100}%" title="You, as far as this computer knows"></span>
    <span class="credit">© OpenStreetMap contributors</span>
  </div>
  <p class="legend"><span class="key you-key"></span> you · <span class="key park-key"></span> parks (click one)</p>
{/if}

<style>
  .area {
    position: relative;
    width: 100%;
    max-width: 260px;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--panel-2);
  }
  .area img {
    position: absolute;
    width: 33.34%;
    height: 33.34%;
    display: block;
  }
  .ring {
    position: absolute;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    border: 2px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    pointer-events: none;
  }
  .you,
  .park {
    position: absolute;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    padding: 0;
  }
  .you {
    width: 12px;
    height: 12px;
    background: var(--accent);
    border: 2px solid var(--panel);
    pointer-events: none;
  }
  .park {
    width: 12px;
    height: 12px;
    min-width: 0;
    background: var(--ok);
    border: 2px solid var(--panel);
    cursor: pointer;
  }
  .credit {
    position: absolute;
    right: 0;
    bottom: 0;
    padding: 0 3px;
    font-size: 0.55rem;
    color: #333;
    background: rgb(255 255 255 / 70%);
    pointer-events: none;
  }
  .legend {
    margin: 2px 0 0;
    font-size: 0.65rem;
    color: var(--muted);
  }
  .key {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    vertical-align: middle;
  }
  .you-key {
    background: var(--accent);
  }
  .park-key {
    background: var(--ok);
  }
</style>
