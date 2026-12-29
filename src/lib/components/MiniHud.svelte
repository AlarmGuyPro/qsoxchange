<script lang="ts">
  // The mini HUD (as VK Contest Analyzer has it): the score, the rate and the time since the last contact, in a small
  // window kept on top of everything, to see over another program or on a corner of the screen.
  import { onMount } from "svelte";
  import type { LogView } from "$lib/api";
  import { mini } from "$lib/hud";
  import HudPin from "./HudPin.svelte";

  let { view }: { view: LogView } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(t);
  });

  let m = $derived(mini(view.qsos, now));
  let mults = $derived(view.score.groups.reduce((n, g) => n + g.mults, 0));
  let general = $derived(view.contest.general);
  /** Quiet for a while: the time since the last contact shows it. */
  let quiet = $derived(m.sinceLast != null && m.sinceLast >= 10);
</script>

<div class="hud">
  <div class="top">
    <span class="call mono">{view.setup.station.callsign}</span>
    <HudPin />
  </div>
  <div class="cells">
    {#if !general}
      <div class="cell big" title="The claimed score"><b>{view.score.total.toLocaleString()}</b><span>score</span></div>
    {/if}
    <div class="cell" title="Contacts that count"><b>{view.score.qsos.toLocaleString()}</b><span>QSOs</span></div>
    {#if !general && mults}
      <div class="cell" title="Multipliers"><b>{mults.toLocaleString()}</b><span>mults</span></div>
    {/if}
    <div class="cell" title="Contacts in the last hour"><b>{m.last60}</b><span>/hr (60m)</span></div>
    <div class="cell" title="QSOs an hour by the last ten minutes"><b>{m.last10}</b><span>/hr (10m)</span></div>
    <div class="cell" class:quiet title="Minutes since the last contact"><b>{m.sinceLast == null ? "–" : m.sinceLast}</b><span>min since last</span></div>
  </div>
</div>

<style>
  .hud {
    padding: 6px 10px;
    height: 100vh;
    box-sizing: border-box;
    background: var(--bg);
    color: var(--fg);
    overflow: hidden;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.75rem;
    color: var(--muted);
  }
  .call {
    color: var(--accent);
    font-weight: 700;
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(70px, 1fr));
    gap: 4px 10px;
    margin-top: 2px;
  }
  .cell {
    display: flex;
    flex-direction: column;
    line-height: 1.1;
  }
  .cell b {
    font-size: 1.35rem;
    font-variant-numeric: tabular-nums;
  }
  .cell.big {
    grid-column: 1 / -1;
  }
  .cell.big b {
    font-size: 1.9rem;
    color: var(--accent);
  }
  .cell span {
    font-size: 0.7rem;
    color: var(--muted);
  }
  .cell.quiet b {
    color: var(--bad);
  }
</style>
