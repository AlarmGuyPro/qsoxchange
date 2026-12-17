<script lang="ts">
  import PopOutButton from "./PopOutButton.svelte";
  import { needIndex } from "$lib/needed.svelte";
  import { onMount } from "svelte";
  import { api, errorText, hhmm, type DxpedRow, type QsoRow, type Spot } from "$lib/api";

  let {
    spots,
    qsos,
    onspot,
    onpopout,
  }: {
    /** Recent cluster spots, oldest first. */
    spots: Spot[];
    /** The whole log, to tell which DXpeditions are to needed countries. */
    qsos: QsoRow[];
    onspot: (spot: Spot) => void;
    /** Pop this panel out into its own window; none when it already is. */
    onpopout?: () => void;
  } = $props();

  let list = $state<DxpedRow[]>([]);
  let error = $state("");
  let busy = $state(false);
  let showSoon = $state(false);

  async function load(action: () => Promise<{ list: DxpedRow[] }>) {
    busy = true;
    try {
      list = (await action()).list;
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    load(api.dxpedStatus);
    // The backend refreshes the list now and then; pick that up, and days ending.
    const timer = setInterval(() => load(api.dxpedStatus), 30 * 60_000);
    return () => clearInterval(timer);
  });

  const today = () => new Date().toISOString().slice(0, 10);
  let active = $derived(list.filter((d) => d.start <= today()));
  let soon = $derived(list.filter((d) => d.start > today()));

  let worked = $derived(needIndex(qsos).dxcc);

  /** The latest spot of each DXpedition in the last hour. */
  let lastSpot = $derived.by(() => {
    const cutoff = Date.now() - 60 * 60_000;
    const m = new Map<string, Spot>();
    for (const s of spots) {
      if (s.dxpedition && new Date(s.time).getTime() >= cutoff) m.set(key(s.dxpedition), s);
    }
    return m;
  });

  function key(d: { call: string; start: string }): string {
    return `${d.call}|${d.start}`;
  }

  function day(iso: string): string {
    return new Date(`${iso}T00:00:00Z`).toLocaleDateString(undefined, { day: "numeric", month: "short", timeZone: "UTC" });
  }

  /** The calls to show: the full ones named, else the listed call or prefix. */
  const calls = (d: DxpedRow) => (d.calls.length ? d.calls.join(", ") : d.call);
</script>

<section>
  <div class="head">
    <h3>DXpeditions</h3>
    {#if active.length}<span class="count" title="On the air now">{active.length}</span>{/if}
    <button class="link" onclick={() => load(api.dxpedDownload)} disabled={busy} title="Download NG3K's list again">
      {busy ? "…" : "↻"}
    </button>
    {#if onpopout}<PopOutButton onclick={onpopout} />{/if}
  </div>
  {#if error}
    <p class="bad">{error}</p>
  {:else if !list.length && !busy}
    <p class="muted">No list yet. ↻ downloads NG3K's Announced DX Operations.</p>
  {/if}

  {#snippet row(d: DxpedRow, on: boolean)}
    {@const s = lastSpot.get(key(d))}
    {@const need = d.dxcc != null && !worked.has(d.dxcc)}
    <li>
      <button
        class:spotted={!!s}
        disabled={!s}
        onclick={() => s && onspot(s)}
        title="{d.entity} · {calls(d)} · {day(d.start)}–{day(d.end)}{d.qsl ? ` · QSL ${d.qsl}` : ''}{d.info
          ? `\n${d.info}`
          : ''}{s ? `\nSpotted on ${s.freq_khz.toFixed(1)} at ${hhmm(s.time)}. Click to log.` : ''}"
      >
        <span class="mono call">{d.call}</span>
        <span class="entity" title={d.entity}>{d.entity}</span>
        {#if s}
          <span class="mono spot">{s.freq_khz.toFixed(1)}</span>
        {:else}
          <span class="when">{on ? `to ${day(d.end)}` : day(d.start)}</span>
        {/if}
        {#if need}<span class="tag" title="ATNO, an all-time new one: a country not yet in any of your logs">ATNO</span>{:else}<span></span>{/if}
      </button>
    </li>
  {/snippet}

  {#if active.length}
    <ul>
      {#each active as d (key(d))}{@render row(d, true)}{/each}
    </ul>
  {/if}
  {#if soon.length}
    <button class="link more" onclick={() => (showSoon = !showSoon)}>
      {showSoon ? "▾" : "▸"} Starting in the next 30 days ({soon.length})
    </button>
    {#if showSoon}
      <ul>
        {#each soon as d (key(d))}{@render row(d, false)}{/each}
      </ul>
    {/if}
  {/if}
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
    gap: 6px;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .count {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .head .link {
    margin-left: auto;
  }
  .link {
    all: unset;
    cursor: pointer;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .link:hover {
    color: var(--fg);
  }
  p {
    margin: 2px 0;
    font-size: 0.85rem;
  }
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--bad);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: auto;
    max-height: 14em;
  }
  li button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: grid;
    grid-template-columns: 5.2em 1fr auto auto;
    gap: 6px;
    align-items: center;
    padding: 2px 4px;
    border-radius: 3px;
    font-size: 0.85rem;
  }
  li button.spotted {
    cursor: pointer;
  }
  li button.spotted:hover,
  li button.spotted:focus-visible {
    background: var(--hover);
  }
  .call {
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spotted .call,
  .spot {
    color: var(--accent);
  }
  /* One line per spot: a long name is cut short, and shown whole on hover. */
  .entity {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .tag {
    padding: 0 5px;
    border: 1px solid var(--accent);
    border-radius: 8px;
    color: var(--accent);
    font-size: 0.7rem;
    font-weight: 700;
  }
</style>
