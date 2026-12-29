<script lang="ts">
  // The operator HUD (as VK Contest Analyzer has it), for a multi-operator station: each operator's contacts, their
  // last hour, their rate on the air and their share of the time on the air, with who's on now, in a small window kept
  // on top of everything.
  import { onMount } from "svelte";
  import type { LogView } from "$lib/api";
  import { hm } from "$lib/contestinfo";
  import { operators } from "$lib/hud";
  import HudPin from "./HudPin.svelte";

  let { view }: { view: LogView } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(t);
  });

  let ops = $derived(operators(view.qsos, view.setup.station.callsign, now));
  const ago = (t: number) => {
    const m = Math.max(0, Math.round((now - t) / 60_000));
    return m < 60 ? `${m}m ago` : `${hm(now - t)} ago`;
  };
</script>

<div class="hud">
  <div class="top">
    <span>Operators</span>
    <HudPin />
  </div>
  {#if ops.list.length < 2}
    <p class="muted">One operator so far. Pick the operator at the entry line (multi-operator logs) and each shows here.</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th>Op</th>
          <th title="Contacts that count">QSOs</th>
          <th title="Contacts in the last hour">60m</th>
          <th title="Contacts an hour on the air">Rate</th>
          <th title="Time on the air (gaps under half an hour between contacts)">On</th>
          <th title="Share of all the operators' time on the air">Share</th>
          <th>Last</th>
        </tr>
      </thead>
      <tbody>
        {#each ops.list as o (o.op)}
          <tr class:current={o.op === ops.current}>
            <td class="mono"><b>{o.op}</b>{#if o.op === ops.current}<span class="now" title="Logged the latest contact"> on</span>{/if}</td>
            <td>{o.qsos.toLocaleString()}</td>
            <td>{o.last60}</td>
            <td>{o.rate}</td>
            <td>{hm(o.on)}</td>
            <td><span class="bar" style="width: {Math.round(o.share * 40)}px"></span> {Math.round(o.share * 100)}%</td>
            <td class="muted">{ago(o.last)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>

<style>
  .hud {
    padding: 6px 10px;
    height: 100vh;
    box-sizing: border-box;
    background: var(--bg);
    color: var(--fg);
    overflow: auto;
    font-size: 0.85rem;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.75rem;
    color: var(--muted);
  }
  table {
    border-collapse: collapse;
    width: 100%;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    text-align: left;
    padding: 2px 6px 2px 0;
    white-space: nowrap;
  }
  th {
    font-size: 0.7rem;
    color: var(--muted);
    font-weight: normal;
  }
  tr.current td {
    color: var(--accent);
  }
  .now {
    font-size: 0.7rem;
  }
  .bar {
    display: inline-block;
    height: 6px;
    background: var(--accent);
    border-radius: 3px;
    vertical-align: middle;
  }
  .muted {
    color: var(--muted);
  }
  p {
    margin: 6px 0 0;
  }
</style>
