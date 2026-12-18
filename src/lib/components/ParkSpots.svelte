<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText, type ParkSpot } from "$lib/api";
  import { bandOfKhz } from "$lib/bands";

  /** Activators on the air now, from POTA's and ParksnPeaks' spots: click one to tune to it and fill in its call
   * (and its park, in a park log). Refreshed each minute while it's shown; it needs the internet. */
  let {
    band = "",
    worked,
    onwork,
  }: {
    /** The entry line's band, for "my band only". */
    band?: string;
    /** Whether a park is one worked before (for hunters): marked NEW otherwise. */
    worked?: (reference: string) => boolean;
    onwork: (spot: ParkSpot) => void;
  } = $props();

  const FILTER_KEY = "qsoxchange.parkspots.filter";
  type Filter = { myBand: boolean; program: "" | "POTA" | "WWFF" };
  function savedFilter(): Filter {
    try {
      const f = JSON.parse(localStorage.getItem(FILTER_KEY) ?? "{}");
      return { myBand: !!f.myBand, program: f.program === "POTA" || f.program === "WWFF" ? f.program : "" };
    } catch {
      return { myBand: false, program: "" };
    }
  }
  let filter = $state<Filter>(savedFilter());
  $effect(() => {
    const text = JSON.stringify(filter);
    try {
      localStorage.setItem(FILTER_KEY, text);
    } catch {
      // Not kept: it lasts until QSOXchange closes.
    }
  });

  let spots = $state<ParkSpot[]>([]);
  let error = $state("");
  let loaded = $state(false);
  let now = $state(Date.now());

  let fetchedAt = 0;
  async function refresh() {
    // Not while QSOXchange is minimised or out of sight: it looks again when it's back.
    if (document.hidden) return;
    fetchedAt = Date.now();
    try {
      spots = await api.parkSpots();
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      loaded = true;
      now = Date.now();
    }
  }
  onMount(() => {
    refresh();
    // ParksnPeaks asks for no more than once a minute.
    const id = setInterval(refresh, 60_000);
    const back = () => {
      if (!document.hidden && Date.now() - fetchedAt > 60_000) refresh();
    };
    document.addEventListener("visibilitychange", back);
    const tick = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      clearInterval(id);
      clearInterval(tick);
      document.removeEventListener("visibilitychange", back);
    };
  });

  let shown = $derived(
    spots.filter(
      (s) => (!filter.program || s.program === filter.program) && (!filter.myBand || !band || bandOfKhz(s.freq_khz) === band),
    ),
  );
  const age = (t: string) => {
    const m = Math.max(0, Math.round((now - new Date(t).getTime()) / 60_000));
    return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h`;
  };
</script>

<section>
  <div class="head">
    <h3>Park spots</h3>
    <span class="muted small">{shown.length}{shown.length !== spots.length ? ` of ${spots.length}` : ""}</span>
  </div>
  <div class="filters">
    <label class="check" title="Only the spots on the entry line's band"><input type="checkbox" bind:checked={filter.myBand} /> {band || "My band"}</label>
    <select bind:value={filter.program} aria-label="Which program">
      <option value="">POTA and WWFF</option>
      <option value="POTA">POTA</option>
      <option value="WWFF">WWFF (VKFF)</option>
    </select>
    <button class="refresh" onclick={refresh} title="Look for new spots now">↻</button>
  </div>
  {#if error && !spots.length}
    <p class="muted small">Can't reach the spots: {error}</p>
  {:else if !loaded}
    <p class="muted small">Looking for spots…</p>
  {/if}
  <ul>
    {#each shown.slice(0, 60) as s (`${s.activator}|${s.reference}|${s.time}`)}
      {@const isNew = worked && !worked(s.reference)}
      <li>
        <button
          onclick={() => onwork(s)}
          title="{s.activator} at {s.reference}{s.park_name ? ` (${s.park_name})` : ''}, {s.freq_khz.toFixed(1)} kHz {s.mode}{s.comments
            ? `: ${s.comments}`
            : ''} · spotted by {s.spotter} on {s.source}. Click to tune and fill in."
        >
          <span class="age muted">{age(s.time)}</span>
          <span class="call mono">{s.activator}</span>
          <span class="freq mono">{s.freq_khz.toFixed(1)}</span>
          <span class="mode muted">{s.mode}</span>
          <span class="ref mono" class:new={isNew}>{s.reference}</span>
          <span class="name muted">{s.park_name}</span>
          {#if isNew}<span class="newtag">NEW</span>{/if}
        </button>
      </li>
    {:else}
      {#if loaded && !error}<li class="muted small">No spots{filter.myBand || filter.program ? " here" : ""} right now.</li>{/if}
    {/each}
  </ul>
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
    gap: 4px;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent);
  }
  .filters {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.75rem;
  }
  .filters select {
    font-size: 0.75rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .refresh {
    margin-left: auto;
    font-size: 0.75rem;
    padding: 0 6px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 320px;
    overflow: auto;
  }
  li button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: grid;
    grid-template-columns: 2.4em 6.5em 5em 3em 6.5em 1fr auto;
    gap: 6px;
    align-items: center;
    padding: 2px 4px;
    font-size: 0.78rem;
    cursor: pointer;
    border-radius: 3px;
  }
  li button:hover,
  li button:focus-visible {
    background: var(--hover);
  }
  .call {
    font-weight: 700;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ref.new {
    color: var(--ok);
    font-weight: 700;
  }
  .newtag {
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--ok);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
    margin: 0;
  }
</style>
