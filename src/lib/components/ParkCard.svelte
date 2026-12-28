<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type ParkInfo, type ParkMap } from "$lib/api";
  import { parkData } from "$lib/parks.svelte";
  import { parkProgram } from "$lib/exchange";

  /** The park log's references (AU-1961, VKFF-0195): what and where each is, and a map, from what's kept on this
   * computer, so it's all there offline. Refresh details looks them up again online. */
  /** `side`: the map beside the details, not under them, where height is short (the New log form). */
  let { references, side = false }: { references: string[]; side?: boolean } = $props();

  let infos = $state<(ParkInfo | null)[]>([]);
  let map = $state<ParkMap | null>(null);
  let busy = $state(false);
  let said = $state("");

  /** Directions there in Google Maps (the website, on a computer), as the field view's map has: to the first
   * reference with a position. Not when it's the New log form's card, beside its map. */
  const there = $derived(infos.find((i) => i?.latitude != null && i?.longitude != null) ?? null);
  function directions() {
    if (!there) return;
    const url = `https://www.google.com/maps/dir/?api=1&destination=${there.latitude!.toFixed(6)},${there.longitude!.toFixed(6)}`;
    openUrl(url).catch((e) => (said = `Couldn't open Google Maps: ${errorText(e)}`));
  }

  async function load(refs: string[]) {
    infos = await api.parkLookup(refs).catch(() => []);
    // One map: the first reference with a position (a POTA park and its WWFF reference are the same place).
    map = null;
    for (const [i, info] of infos.entries()) {
      if (info?.latitude == null) continue;
      map = await api.parkMap(refs[i]).catch(() => null);
      if (map) break;
    }
  }

  // Again when the background look-up (a park log opened online) has finished.
  $effect(() => {
    const refs = [...references];
    void parkData.version;
    if (refs.length) load(refs);
  });

  async function refresh() {
    busy = true;
    said = "";
    try {
      const results = await api.parkPrepare([...references]);
      const failed = results.filter((r) => r.error);
      said = failed.length ? failed.map((r) => r.error).join("; ") : "Up to date, and kept for offline use";
      await load([...references]);
    } catch (e) {
      said = errorText(e);
    } finally {
      busy = false;
    }
  }

  const where = (i: ParkInfo) =>
    [i.location, i.grid, i.latitude != null && i.longitude != null ? `${i.latitude.toFixed(3)}, ${i.longitude.toFixed(3)}` : ""]
      .filter(Boolean)
      .join(" · ");
  let unknown = $derived(references.filter((_, i) => !infos[i]));
</script>

<section class:side>
  <div class="head">
    <h3>Park</h3>
    <button class="refresh" onclick={refresh} disabled={busy} title="Look the parks up online again, and keep them and the map for the field">
      {busy ? "Looking up…" : "Refresh details"}
    </button>
  </div>
  <div class="body">
  <div class="info">
  {#each references as ref, i (ref)}
    {@const info = infos[i]}
    <div class="ref">
      <span class="prog">{(info?.program ?? parkProgram(ref)) === "AUSPARKS" ? "AUSParks" : (info?.program ?? parkProgram(ref))}</span>
      <span class="mono">{ref}</span>
    </div>
    {#if info}
      <p class="name">
        {#if info.website}
          <a
            href={info.website.startsWith("http") ? info.website : `https://${info.website}`}
            onclick={(e) => {
              e.preventDefault();
              openUrl(info.website.startsWith("http") ? info.website : `https://${info.website}`);
            }}>{info.name}</a
          >
        {:else}{info.name}{/if}
      </p>
      {#if where(info)}<p class="muted small">{where(info)}</p>{/if}
    {/if}
  {/each}
  </div>
  {#if map}
    <div class="mapbox">
    <div class="map" role="img" aria-label="Map of {infos.find(Boolean)?.name ?? 'the park'}">
      {#each map.tiles as t (`${t.col},${t.row}`)}
        <img src="data:image/png;base64,{t.png}" alt="" style:left="{(t.col * 100) / 3}%" style:top="{(t.row * 100) / 3}%" />
      {/each}
      <span class="pin" style:left="{map.x * 100}%" style:top="{map.y * 100}%"></span>
    </div>
    <p class="credit">© OpenStreetMap contributors</p>
    </div>
  {/if}
  {#if there && !side}
    <button class="directions" onclick={directions} title="Open Google Maps with directions to {there.reference}">🧭 Directions in Google Maps</button>
  {/if}
  </div>
  {#if unknown.length}
    <p class="muted small">
      {unknown.join(", ")}: not looked up yet. With an internet connection (before you head out), Refresh details keeps
      the name and a map on this computer for the field.
    </p>
  {/if}
  {#if said}<p class="small said">{said}</p>{/if}
</section>

<style>
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  /* The map beside the details where the card is wide enough, under them where it isn't. */
  section.side {
    container-type: inline-size;
  }
  @container (min-width: 320px) {
    .side .body {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 150px;
      gap: 12px;
      align-items: start;
    }
  }
  .side .map {
    max-width: 260px;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent);
  }
  .refresh {
    font-size: 0.72rem;
    padding: 1px 8px;
  }
  .ref {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  .prog {
    font-size: 0.65rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    padding: 0 5px;
    border-radius: 3px;
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .name {
    margin: 0;
    font-weight: 700;
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 0.78rem;
  }
  .muted {
    color: var(--muted);
  }
  .said {
    color: var(--muted);
    margin-top: 4px;
  }
  /* The 3 × 3 tiles, square, with the park marked. */
  .map {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    margin-top: 8px;
    overflow: hidden;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--panel-2);
  }
  .map img {
    position: absolute;
    width: 33.34%;
    height: 33.34%;
    display: block;
  }
  .pin {
    position: absolute;
    width: 14px;
    height: 14px;
    margin: -7px 0 0 -7px;
    border-radius: 50%;
    background: var(--accent);
    border: 2px solid #fff;
    box-shadow: 0 0 0 2px rgb(0 0 0 / 0.35);
  }
  .credit {
    font-size: 0.65rem;
    color: var(--muted);
    text-align: right;
  }
  .directions {
    margin-top: 6px;
  }
</style>
