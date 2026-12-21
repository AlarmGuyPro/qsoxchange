<script lang="ts">
  import { onMount } from "svelte";
  import Modal from "./Modal.svelte";
  import { api, type DxccEntity, type LogView } from "$lib/api";
  import { needIndex } from "$lib/needed.svelte";
  import { needPlan, openingsByContinent, type Opening } from "$lib/needplan";

  /** What you need, country by country: the bands each is still missing (in a mode, or any), and when each band has
   * opened to its continent in your log, so you know when to look. New countries first, then those nearest done. */
  let { view, onclose }: { view: LogView; onclose: () => void } = $props();

  let entities = $state<DxccEntity[]>([]);
  onMount(() => {
    api.dxccEntities().then((e) => (entities = e)).catch(() => {});
  });

  const BANDS = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];
  let cls = $state("");
  let newOnly = $state(false);
  let search = $state("");
  let bands = $state<string[]>(["160m", "80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m"]);

  let opens = $derived(openingsByContinent(view.qsos));
  let rows = $derived.by(() => {
    const ix = needIndex(view.qsos);
    const q = search.trim().toLowerCase();
    return needPlan(entities, ix, opens, BANDS.filter((b) => bands.includes(b)), cls).filter(
      (r) => (!newOnly || r.isNew) && (!q || r.name.toLowerCase().includes(q) || r.prefix.toLowerCase().startsWith(q)),
    );
  });
  const hours = (o: Opening) => `${String(o.from).padStart(2, "0")}–${String((o.from + o.width) % 24).padStart(2, "0")}Z`;
  const CONT: Record<string, string> = { EU: "Europe", NA: "North America", SA: "South America", AS: "Asia", AF: "Africa", OC: "Oceania", AN: "Antarctica" };
  function toggle(b: string) {
    bands = bands.includes(b) ? bands.filter((x) => x !== b) : [...bands, b];
  }
</script>

<Modal title="What you need" {onclose} wide>
  <div class="filters">
    <input type="search" bind:value={search} placeholder="Country or prefix" aria-label="Find a country" />
    <select bind:value={cls} aria-label="Mode">
      <option value="">Any mode</option>
      <option value="PH">Phone</option>
      <option value="CW">CW</option>
      <option value="DG">Data</option>
    </select>
    <label class="check"><input type="checkbox" bind:checked={newOnly} /> New countries only</label>
  </div>
  <div class="bands" role="group" aria-label="Bands">
    {#each BANDS as b (b)}<button class:on={bands.includes(b)} onclick={() => toggle(b)}>{b.replace("m", "")}</button>{/each}
  </div>
  <p class="muted small">
    {rows.length} {rows.length === 1 ? "country" : "countries"} still missing a band{cls ? ` in ${cls === "PH" ? "phone" : cls === "CW" ? "CW" : "data"}` : ""}.
    The times are when each band has been busiest to that continent in this log: where to look.
  </p>
  <div class="list">
    {#each rows.slice(0, 300) as r (r.dxcc)}
      <div class="row">
        <span class="who"><b>{r.name}</b> <span class="muted mono">{r.prefix} · {r.cont}</span>{#if r.isNew}<i class="new">NEW</i>{/if}</span>
        <span class="miss">
          {#each r.missing as m (m.band)}
            <span class="slot" class:open={!!m.open} title={m.open ? `${m.band} has been busiest to ${CONT[r.cont] ?? r.cont} from ${hours(m.open)} in this log (${m.open.n} contacts)` : `${m.band}: no contacts to ${CONT[r.cont] ?? r.cont} in this log yet`}>
              {m.band.replace("m", "")}{#if m.open}<i>{hours(m.open)}</i>{/if}
            </span>
          {/each}
        </span>
      </div>
    {:else}
      <p class="muted">{entities.length ? "Nothing missing on these bands." : "…"}</p>
    {/each}
    {#if rows.length > 300}<p class="muted small">The first 300: search to find others.</p>{/if}
  </div>
  {#snippet footer()}
    <button onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .filters input[type="search"] {
    flex: 1;
    min-width: 12em;
  }
  .check {
    display: flex;
    gap: 4px;
    align-items: center;
    font-size: 0.85rem;
  }
  .bands {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin: 8px 0 4px;
  }
  .bands button {
    font-size: 0.75rem;
    padding: 1px 8px;
    opacity: 0.55;
  }
  .bands button.on {
    opacity: 1;
    border-color: var(--accent);
    color: var(--accent);
  }
  .small {
    font-size: 0.78rem;
    margin: 4px 0 6px;
  }
  .list {
    max-height: 60vh;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(12em, 18em) 1fr;
    gap: 10px;
    align-items: baseline;
    padding: 3px 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
    font-size: 0.85rem;
  }
  .new {
    font-style: normal;
    font-size: 0.62rem;
    font-weight: 700;
    margin-left: 6px;
    padding: 0 4px;
    border-radius: 3px;
    color: var(--panel);
    background: var(--accent);
  }
  .miss {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
  }
  .slot {
    font: 0.72rem ui-monospace, Menlo, monospace;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 3px;
    color: var(--muted);
  }
  .slot.open {
    color: var(--fg);
    border-color: color-mix(in srgb, var(--accent) 60%, var(--border));
  }
  .slot i {
    font-style: normal;
    margin-left: 4px;
    color: var(--accent);
  }
</style>
