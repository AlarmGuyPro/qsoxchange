<script lang="ts">
  import { onMount } from "svelte";
  import type { LogView } from "$lib/api";
  import { SOTA_NEEDED, summitProgress } from "$lib/summit";

  /** A summit activation's side panel: each summit's different stations on the UTC day toward the four that activate
   * it, the summit-to-summit contacts, and when the UTC day turns over. Works offline. */
  let { view }: { view: LogView } = $props();

  // A clock for the UTC day.
  let now = $state(Date.now());
  onMount(() => {
    const id = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(id);
  });

  const iso = (t: number) => new Date(t).toISOString();
  const hhmm = (t: string) => t.slice(11, 16);
  let today = $derived(iso(now).slice(0, 10));
  // Today's, or the last day with contacts if there are none today.
  let day = $derived.by(() => {
    const counted = view.qsos.filter((q) => !q.dupe);
    if (counted.some((q) => q.time.startsWith(today))) return today;
    return counted.reduce((d, q) => (q.time.slice(0, 10) > d ? q.time.slice(0, 10) : d), "") || today;
  });
  let summits = $derived.by(() => {
    const progress = summitProgress(view.qsos, day);
    const mine = view.setup.sent_number.trim().toUpperCase();
    return mine && !progress.some((p) => p.summit === mine)
      ? [...progress, { summit: mine, stations: 0, activatedAt: null, s2s: 0 }]
      : progress;
  });
  let midnight = $derived(new Date(`${today}T00:00:00Z`).getTime() + 86_400_000);
  let left = $derived(Math.max(0, Math.round((midnight - now) / 60_000)));
</script>

<section>
  <h3>Summit activation</h3>
  {#if day !== today}<p class="small muted">{day} (UTC)</p>{/if}
  {#each summits as s (s.summit)}
    <p class="summit">
      <span class="mono">{s.summit}</span>
      <span class:ok={s.stations >= SOTA_NEEDED}>{s.stations} of {SOTA_NEEDED}</span>
    </p>
    <div class="bar"><div class:ok={s.stations >= SOTA_NEEDED} style="width: {Math.min(100, (s.stations / SOTA_NEEDED) * 100)}%"></div></div>
    {#if s.activatedAt}
      <p class="small ok">Activated at {hhmm(s.activatedAt)} UTC</p>
    {:else}
      <p class="small muted">{SOTA_NEEDED - s.stations} more {SOTA_NEEDED - s.stations === 1 ? "station" : "stations"} to activate</p>
    {/if}
    {#if s.s2s}<p class="small">{s.s2s} summit to summit</p>{/if}
  {/each}
  <p class="small" class:warn={left < 120}>New UTC day in {Math.floor(left / 60)} h {left % 60} min</p>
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
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent);
  }
  p {
    margin: 0;
  }
  .summit {
    display: flex;
    justify-content: space-between;
    font-weight: 700;
  }
  .small {
    font-size: 0.78rem;
  }
  .muted {
    color: var(--muted);
  }
  .ok {
    color: var(--ok);
  }
  .warn {
    color: var(--warn);
    font-weight: 700;
  }
  .bar {
    height: 6px;
    background: var(--border);
    border-radius: 3px;
    overflow: hidden;
  }
  .bar > div {
    height: 100%;
    background: var(--accent);
  }
  .bar > div.ok {
    background: var(--ok);
  }
</style>
