<script lang="ts">
  import { onMount } from "svelte";
  import { api, type DxccEntity, type LogView } from "$lib/api";
  import { locatorToLatLon } from "$lib/contestinfo";
  import { needIndex } from "$lib/needed.svelte";
  import { grayShared, type Place, type Shared } from "$lib/grayneed";

  /** The gray line and the countries you need: those in it with you now, and those that will be at your next sunset
   * and sunrise, when a long-path or low-band contact with them is likeliest. */
  let { view }: { view: LogView } = $props();

  let entities = $state<DxccEntity[]>([]);
  let coords = $state(new Map<number, [number, number]>());
  let now = $state(new Date());
  onMount(() => {
    Promise.all([api.dxccEntities(), api.dxccCoords()])
      .then(([e, c]) => {
        entities = e;
        coords = new Map(c.map(([d, lat, lon]) => [d, [lat, lon]]));
      })
      .catch(() => {});
    const t = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(t);
  });

  let me = $derived(locatorToLatLon(view.setup.station.locator));
  /** The countries still needed: never worked, or worked and not confirmed on any band. */
  let places = $derived.by((): Place[] => {
    const ix = needIndex(view.qsos);
    const confirmed = new Set([...ix.confirmed].map((k) => Number(k.split("|")[0])));
    const out: Place[] = [];
    for (const e of entities) {
      const at = coords.get(e.dxcc);
      if (!at || confirmed.has(e.dxcc)) continue;
      out.push({ dxcc: e.dxcc, name: e.name, lat: at[0], lon: at[1], need: ix.dxcc.has(e.dxcc) ? "confirm" : "new" });
    }
    return out;
  });
  let shared = $derived(me && places.length ? grayShared(me, places, now) : null);

  const z = (d: Date) => `${d.toISOString().slice(11, 16)}Z`;
  const inText = (d: Date) => {
    const m = Math.max(0, Math.round((d.getTime() - now.getTime()) / 60_000));
    return m >= 60 ? `in ${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}` : `in ${m} min`;
  };
</script>

{#snippet list(s: Shared)}
  {#if s.places.length}
    <div class="chips">
      {#each s.places.slice(0, 18) as p (p.dxcc)}
        <span class="chip" class:new={p.need === "new"} title="{p.name}: {p.need === 'new' ? 'never worked' : 'worked, not confirmed'}, in the gray line then"
          >{p.name}{#if p.need === "new"}<b>NEW</b>{:else}<i>QSL</i>{/if}</span
        >
      {/each}
      {#if s.places.length > 18}<span class="muted small">and {s.places.length - 18} more</span>{/if}
    </div>
  {:else}
    <p class="muted small">No country you need is in it then.</p>
  {/if}
{/snippet}

<section>
  <h3>Gray line</h3>
  {#if !me}
    <p class="muted small">Enter your grid locator in Settings to see the gray line you share with the countries you need.</p>
  {:else if !shared}
    <p class="muted small">…</p>
  {:else}
    {#if shared.now}
      <p class="now" title="You're within 45 minutes of your {shared.now.kind}: so are these countries you need, of theirs">
        In the gray line now ({shared.now.kind} {z(shared.now.at)}), with:
      </p>
      {@render list(shared.now)}
    {/if}
    {#each shared.next as s (s.at.getTime())}
      <p class="when" title="The needed countries within 45 minutes of their own sunrise or sunset at your {s.kind}">
        Your {s.kind} <b class="mono">{z(s.at)}</b> <span class="muted">{inText(s.at)}</span>
      </p>
      {@render list(s)}
    {/each}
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
    gap: 4px;
  }
  h3 {
    margin: 0 0 2px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 0.75rem;
  }
  .now {
    font-size: 0.82rem;
    font-weight: 600;
    color: var(--ok);
  }
  .when {
    margin-top: 4px;
    font-size: 0.8rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
  }
  .chip {
    display: inline-flex;
    gap: 4px;
    align-items: baseline;
    font-size: 0.72rem;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 3px;
  }
  .chip.new {
    border-color: var(--accent);
  }
  .chip b {
    font-size: 0.6rem;
    color: var(--accent);
  }
  .chip i {
    font-style: normal;
    font-size: 0.6rem;
    color: var(--muted);
  }
</style>
