<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText, hhmm, type DxccEntity, type DxpedRow, type QsoRow, type Spot } from "$lib/api";
  import { needIndex } from "$lib/needed.svelte";
  import { chase, loadChase, saveChase } from "$lib/chase.svelte";
  import { chaseDone, chaseMatches, parseBands, type ChaseItem } from "$lib/chase";

  let {
    spots,
    qsos,
    onspot,
  }: {
    /** Recent cluster spots, oldest first. */
    spots: Spot[];
    /** The open log: what's been worked is judged across every log, with this one as it is now. */
    qsos: QsoRow[];
    onspot: (spot: Spot) => void;
  } = $props();

  /** A spot counts as on the air for this long. */
  const ON_MS = 30 * 60_000;

  let entities = $state<DxccEntity[]>([]);
  let dxpeds = $state<DxpedRow[]>([]);
  let what = $state("");
  let bandsText = $state("");
  let error = $state("");
  let showDone = $state(false);

  onMount(() => {
    loadChase();
    api.dxccEntities().then((e) => (entities = e)).catch(() => {});
    api.dxpedStatus().then((d) => (dxpeds = d.list)).catch(() => {});
  });

  // Ages spots off without waiting for a new one.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  let ix = $derived(needIndex(qsos));
  const today = () => new Date().toISOString().slice(0, 10);

  /** Each item, with its latest spot on the air and any DXpedition to it, on now or soon. */
  let rows = $derived.by(() =>
    chase.items.map((item) => {
      let spot: Spot | null = null;
      for (let i = spots.length - 1; i >= 0; i--) {
        const s = spots[i];
        if (now - new Date(s.time).getTime() > ON_MS) break;
        if (chaseMatches(item, s.call, s.dxcc, s.band)) {
          spot = s;
          break;
        }
      }
      const dxped =
        dxpeds.find((d) => (item.kind === "dxcc" ? d.dxcc === item.dxcc : d.call === item.call || d.calls.includes(item.call ?? ""))) ?? null;
      return { item, spot, dxped, done: chaseDone(item, ix, chase.calls) };
    }),
  );
  /** Spotted first, then on a DXpedition now, then one coming, then the rest. */
  let open = $derived(
    rows
      .filter((r) => !r.done)
      .map((r) => ({ ...r, rank: r.spot ? 0 : r.dxped && r.dxped.start <= today() ? 1 : r.dxped ? 2 : 3 }))
      .sort((a, b) => a.rank - b.rank),
  );
  let done = $derived(rows.filter((r) => r.done));
  let onNow = $derived(open.filter((r) => r.spot).length);

  /** DXpeditions to countries not yet worked, and not already chased: worth adding. */
  let suggestions = $derived(
    dxpeds.filter(
      (d, i) =>
        d.dxcc != null &&
        !ix.dxcc.has(d.dxcc) &&
        !chase.items.some((c) => c.kind === "dxcc" && c.dxcc === d.dxcc) &&
        dxpeds.findIndex((o) => o.dxcc === d.dxcc) === i,
    ),
  );

  function entityFor(text: string): DxccEntity | undefined {
    const t = text.trim().toUpperCase();
    return entities.find((e) => e.name.toUpperCase() === t || `${e.name} (${e.prefix})`.toUpperCase() === t);
  }

  async function save(next: ChaseItem[]) {
    try {
      await saveChase(next);
      error = "";
    } catch (e) {
      error = errorText(e);
    }
  }

  async function add() {
    const text = what.trim();
    if (!text) return;
    const bands = parseBands(bandsText);
    const e = entityFor(text);
    let item: ChaseItem;
    if (e) item = { kind: "dxcc", dxcc: e.dxcc, name: e.name, bands, added: new Date().toISOString() };
    else if (/^[A-Z0-9/]*\d[A-Z0-9/]*$/i.test(text) && /[A-Z]/i.test(text) && text.length >= 3)
      item = { kind: "call", call: text.toUpperCase(), name: text.toUpperCase(), bands, added: new Date().toISOString() };
    else {
      error = `"${text}" isn't a callsign or a country in the country file`;
      return;
    }
    await save([...chase.items, item]);
    what = "";
    bandsText = "";
  }

  function addDxped(d: DxpedRow) {
    save([...chase.items, { kind: "dxcc", dxcc: d.dxcc!, name: d.entity, bands: [], added: new Date().toISOString() }]);
  }

  const remove = (item: ChaseItem) => save(chase.items.filter((i) => i !== item));

  function day(iso: string): string {
    return new Date(`${iso}T00:00:00Z`).toLocaleDateString(undefined, { day: "numeric", month: "short", timeZone: "UTC" });
  }
  const wantedOn = (i: ChaseItem) => (i.bands.length ? i.bands.join(" ") : "any band");
</script>

<section>
  <div class="head">
    <h3>Chase list</h3>
    {#if onNow}<span class="count" title="Spotted in the last 30 minutes">{onNow} on now</span>{/if}
  </div>
  <form
    class="add"
    onsubmit={(e) => {
      e.preventDefault();
      add();
    }}
  >
    <input bind:value={what} list="chase-entities" placeholder="Call or country" aria-label="Call or country to chase" autocomplete="off" spellcheck="false" />
    <input class="bands" bind:value={bandsText} placeholder="Bands" aria-label="Bands (optional)" title="Only on these bands, e.g. 20 40 6m; empty for any" autocomplete="off" />
    <button type="submit" disabled={!what.trim()}>Add</button>
    <datalist id="chase-entities">
      {#each entities as e (e.dxcc)}<option value="{e.name} ({e.prefix})"></option>{/each}
    </datalist>
  </form>
  {#if error}<p class="bad">{error}</p>{/if}

  {#if open.length}
    <ul>
      {#each open as r (r.item)}
        <li>
          <button
            class="row"
            class:spotted={!!r.spot}
            disabled={!r.spot}
            onclick={() => r.spot && onspot(r.spot)}
            title="{r.item.name} · wanted on {wantedOn(r.item)}{r.spot
              ? `\n${r.spot.call} spotted on ${r.spot.freq_khz.toFixed(1)} at ${hhmm(r.spot.time)}. Click to go there.`
              : ''}{r.dxped ? `\nDXpedition ${r.dxped.call}, ${day(r.dxped.start)}–${day(r.dxped.end)}` : ''}"
          >
            <span class="name" class:mono={r.item.kind === "call"}>{r.item.name}</span>
            {#if r.spot}
              <span class="mono spot">{r.spot.call !== r.item.name ? `${r.spot.call} ` : ""}{r.spot.freq_khz.toFixed(1)}</span>
            {:else if r.dxped}
              <span class="when">{r.dxped.start <= today() ? `${r.dxped.call} to ${day(r.dxped.end)}` : `${r.dxped.call} from ${day(r.dxped.start)}`}</span>
            {:else}
              <span class="when">{r.item.bands.length ? r.item.bands.join(" ") : ""}</span>
            {/if}
          </button>
          <button class="link x" onclick={() => remove(r.item)} aria-label="Stop chasing {r.item.name}" title="Stop chasing">✕</button>
        </li>
      {/each}
    </ul>
  {:else if !chase.items.length}
    <p class="muted">
      Add a station or a country you're after. It goes to the top when it's spotted, you're alerted when it's spotted or
      decoded in WSJT-X, and it's ticked off once you've worked it (on every band you give).
    </p>
  {/if}

  {#if done.length}
    <button class="link more" onclick={() => (showDone = !showDone)}>{showDone ? "▾" : "▸"} Worked ({done.length})</button>
    {#if showDone}
      <ul>
        {#each done as r (r.item)}
          <li>
            <span class="row donerow"><span class="name">✓ {r.item.name}</span><span class="when">{wantedOn(r.item)}</span></span>
            <button class="link x" onclick={() => remove(r.item)} aria-label="Take {r.item.name} off the list" title="Take off the list">✕</button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if suggestions.length}
    <p class="muted small">DXpeditions to countries you haven't worked:</p>
    <ul>
      {#each suggestions as d (d.dxcc)}
        <li>
          <span class="row donerow"><span class="name">{d.entity}</span><span class="when">{d.call} {d.start <= today() ? `to ${day(d.end)}` : `from ${day(d.start)}`}</span></span>
          <button class="link x" onclick={() => addDxped(d)} aria-label="Chase {d.entity}" title="Add to the chase list">＋</button>
        </li>
      {/each}
    </ul>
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
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h3 {
    margin: 0;
    flex: 1;
  }
  .count {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--accent);
  }
  .add {
    display: flex;
    gap: 4px;
  }
  .add input {
    flex: 1;
    min-width: 0;
  }
  .add input.bands {
    flex: 0 0 5.5em;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .row {
    all: unset;
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 2px 4px;
    border-radius: 3px;
    font-size: 0.85rem;
  }
  button.row:not(:disabled) {
    cursor: pointer;
  }
  .row.spotted {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  button.row.spotted:hover {
    background: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .spot {
    color: var(--accent);
    font-weight: 700;
  }
  .when {
    color: var(--muted);
    font-size: 0.75rem;
    white-space: nowrap;
  }
  .donerow .name {
    font-weight: 400;
    color: var(--muted);
  }
  .x {
    font-size: 0.8rem;
    padding: 0 4px;
  }
  .more {
    align-self: flex-start;
    font-size: 0.8rem;
  }
  .small {
    font-size: 0.75rem;
    margin: 4px 0 0;
  }
  .muted {
    margin: 0;
    font-size: 0.8rem;
  }
</style>
