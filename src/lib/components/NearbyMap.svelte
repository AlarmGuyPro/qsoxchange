<script lang="ts">
  import { api, type ParkMap } from "$lib/api";

  /** Where you are in a new park log, on a small map with the parks near you as pins to click: the same pins as the
   * phone's map, wider (about 50 km across) so the nearby parks fit. The tiles are kept once fetched, so it shows in
   * the field too; without internet the first time, there's no map. */
  let {
    latitude,
    longitude,
    parks = [],
    chosen = [],
    onpick,
  }: {
    latitude: number;
    longitude: number;
    parks?: { reference: string; name: string; latitude: number | null; longitude: number | null; km: number }[];
    /** The parks in the park box, marked. */
    chosen?: string[];
    onpick?: (reference: string) => void;
  } = $props();

  let map = $state<ParkMap | null>(null);
  let loading = $state(true);
  $effect(() => {
    const [lat, lon] = [latitude, longitude];
    let current = true;
    loading = true;
    api
      .areaMap(lat, lon)
      .then((m) => current && (map = m))
      .catch(() => current && (map = null))
      .finally(() => current && (loading = false));
    return () => (current = false);
  });

  /** A position's place on the map, 0 to 1 across and down (Web Mercator, as the tiles are), or null off it. */
  function onMap(m: ParkMap, lat: number, lon: number): { x: number; y: number } | null {
    const scale = 256 * 2 ** m.zoom;
    const px = ((lon + 180) / 360) * scale;
    const r = (lat * Math.PI) / 180;
    const py = ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * scale;
    const x = (px - m.left) / 768;
    const y = (py - m.top) / 768;
    return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y } : null;
  }
  const pins = $derived(
    map
      ? parks.flatMap((p) => {
          const at = p.latitude != null && p.longitude != null ? onMap(map!, p.latitude, p.longitude) : null;
          return at ? [{ ...p, ...at }] : [];
        })
      : [],
  );
  const off = $derived(parks.length - pins.length);
</script>

{#if map}
  <div class="wrap">
    <div class="map" role="group" aria-label="Map of where you are and the parks near you">
      {#each map.tiles as t (`${t.col},${t.row}`)}
        <img src="data:image/png;base64,{t.png}" alt="" style:left="{(t.col * 100) / 3}%" style:top="{(t.row * 100) / 3}%" />
      {/each}
      {#each pins as p (p.reference)}
        <button
          type="button"
          class="pin"
          class:chosen={chosen.includes(p.reference)}
          style:left="{p.x * 100}%"
          style:top="{p.y * 100}%"
          title="{p.reference} · {p.name} · {p.km < 1 ? '<1' : p.km.toFixed(0)} km: click to use it"
          aria-label="{p.reference}, {p.name}"
          onclick={() => onpick?.(p.reference)}
        ></button>
      {/each}
      <span class="you" style:left="{map.x * 100}%" style:top="{map.y * 100}%" title="You"></span>
    </div>
    <p class="foot">
      <span>
        <span class="key youkey"></span> you · <span class="key pinkey"></span> parks, click one to use it{off > 0
          ? ` (${off} off the map)`
          : ""}
      </span>
      <span class="credit">© OpenStreetMap contributors</span>
    </p>
  </div>
{:else if loading}
  <p class="muted">Getting the map…</p>
{/if}

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 8px;
  }
  .map {
    position: relative;
    width: 100%;
    max-width: 240px;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--panel-2);
  }
  .map img {
    position: absolute;
    width: 33.34%;
    height: 33.34%;
    display: block;
  }
  .pin,
  .you {
    position: absolute;
    width: 14px;
    height: 14px;
    min-height: 0;
    padding: 0;
    margin: -7px 0 0 -7px;
    border-radius: 50%;
    border: 2px solid #fff;
    box-shadow: 0 0 0 2px rgb(0 0 0 / 0.35);
  }
  .pin {
    background: var(--accent);
    cursor: pointer;
  }
  .pin:hover,
  .pin.chosen {
    width: 18px;
    height: 18px;
    margin: -9px 0 0 -9px;
  }
  /* A park in the park box: bigger, ringed in the panel's colour, so it stands apart from you (blue). */
  .pin.chosen {
    border-color: var(--text, #fff);
    box-shadow: 0 0 0 3px var(--accent);
  }
  .you {
    background: var(--cfm);
    pointer-events: none;
    z-index: 1;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 2px 10px;
    margin: 0;
    max-width: 240px;
    font-size: 0.75rem;
  }
  .key {
    display: inline-block;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    vertical-align: middle;
  }
  .pinkey {
    background: var(--accent);
  }
  .youkey {
    background: var(--cfm);
  }
  .credit {
    font-size: 0.7rem;
    color: var(--muted);
  }
  .muted {
    color: var(--muted);
    margin: 4px 0 0;
    font-size: 0.8rem;
  }
</style>
