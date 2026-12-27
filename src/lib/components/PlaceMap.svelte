<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, type ParkMap } from "$lib/api";

  /** A place on a map: a park, a silo or a summit, from OpenStreetMap's tiles (fetched once with internet, then kept
   * for the field), with you on it too when you're on the map, and how far you are from it. */
  let {
    latitude,
    longitude,
    label,
    me = null,
  }: {
    latitude: number;
    longitude: number;
    /** What the place is, for the map's description. */
    label: string;
    /** Where you are, if known. */
    me?: { latitude: number; longitude: number } | null;
  } = $props();

  let map = $state<ParkMap | null>(null);
  let loading = $state(true);
  $effect(() => {
    const [lat, lon] = [latitude, longitude];
    let current = true;
    loading = true;
    api
      .mapAt(lat, lon)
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
  const you = $derived(map && me ? onMap(map, me.latitude, me.longitude) : null);

  /** Great-circle distance, km. */
  function km(a: { latitude: number; longitude: number }, b: { latitude: number; longitude: number }) {
    const rad = Math.PI / 180;
    const dLat = (b.latitude - a.latitude) * rad;
    const dLon = (b.longitude - a.longitude) * rad;
    const h = Math.sin(dLat / 2) ** 2 + Math.cos(a.latitude * rad) * Math.cos(b.latitude * rad) * Math.sin(dLon / 2) ** 2;
    return 2 * 6371 * Math.asin(Math.sqrt(h));
  }
  const away = $derived(me ? km(me, { latitude, longitude }) : null);

  /** Turn-by-turn there: Google Maps' directions (its app on a phone, the website on a computer), from where you are. */
  let directionsError = $state("");
  function directions() {
    directionsError = "";
    const url = `https://www.google.com/maps/dir/?api=1&destination=${latitude.toFixed(6)},${longitude.toFixed(6)}`;
    openUrl(url).catch((e) => (directionsError = `Couldn't open Google Maps: ${e}`));
  }
</script>

<div class="wrap">
  {#if map}
    <div class="map" role="img" aria-label="Map of {label}">
      {#each map.tiles as t (`${t.col},${t.row}`)}
        <img src="data:image/png;base64,{t.png}" alt="" style:left="{(t.col * 100) / 3}%" style:top="{(t.row * 100) / 3}%" />
      {/each}
      <span class="pin" style:left="{map.x * 100}%" style:top="{map.y * 100}%" title={label}></span>
      {#if you}<span class="you" style:left="{you.x * 100}%" style:top="{you.y * 100}%" title="You"></span>{/if}
    </div>
    <p class="foot">
      <span>
        <span class="key pinkey"></span>
        {label}
        {#if me}
          · <span class="key youkey"></span> you{away != null ? `, ${away < 1 ? `${Math.round(away * 1000)} m` : `${away.toFixed(away < 10 ? 1 : 0)} km`} away` : ""}{you ? "" : " (off the map)"}
        {/if}
      </span>
      <span class="credit">© OpenStreetMap contributors</span>
    </p>
  {:else if loading}
    <p class="muted">Getting the map…</p>
  {:else}
    <p class="muted">No map yet: it's fetched with an internet connection, then kept for the field.</p>
  {/if}
  <!-- Directions need only where the place is, not the map: there even when its tiles aren't. -->
  {#if !loading}
    <button class="directions" onclick={directions} title="Open Google Maps with directions to {label}">
      <span aria-hidden="true">🧭</span> Directions in Google Maps
    </button>
    {#if directionsError}<p class="muted">{directionsError}</p>{/if}
  {/if}
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .map {
    position: relative;
    width: 100%;
    max-width: 560px;
    aspect-ratio: 1;
    margin: 0 auto;
    overflow: hidden;
    border-radius: 10px;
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
    width: 16px;
    height: 16px;
    margin: -8px 0 0 -8px;
    border-radius: 50%;
    border: 2px solid #fff;
    box-shadow: 0 0 0 2px rgb(0 0 0 / 0.35);
  }
  .pin {
    background: var(--accent);
  }
  .you {
    background: var(--cfm);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 12px;
    margin: 0;
    font-size: 0.85rem;
  }
  .key {
    display: inline-block;
    width: 10px;
    height: 10px;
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
    margin: 0;
  }
  .directions {
    min-height: 48px;
    width: 100%;
    max-width: 560px;
    margin: 0 auto;
    border-radius: 10px;
    font-size: 1rem;
    font-weight: 700;
    background: var(--panel-2);
    border: 1px solid var(--accent);
    color: var(--accent);
  }
</style>
