<script lang="ts">
  // Multipliers, contact by contact (Debug mults, as VK Contest Analyzer has it): for each contact, what it gave
  // towards each of the contest's multipliers, and whether that was new or which contact had it first. Dupes and
  // contacts that don't count say why. For a rule question, or checking a custom contest's file.
  import Modal from "./Modal.svelte";
  import { api, errorText, type LogView, type MultStep } from "$lib/api";

  let { view, onclose }: { view: LogView; onclose: () => void } = $props();

  let trace = $state<Map<number, MultStep[]>>(new Map());
  let error = $state("");
  $effect(() => {
    void view.qsos.length;
    api
      .contestMultTrace()
      .then((t) => (trace = new Map(t)))
      .catch((e) => (error = errorText(e)));
  });

  /** The contest's kinds of multiplier, as the first traced contact has them. */
  let kinds = $derived([...trace.values()].find((s) => s.length)?.map((s) => (s.per ? `${s.kind} (${s.per})` : s.kind)) ?? []);
  let byId = $derived(new Map(view.qsos.map((q, i) => [q.id, { q, n: i + 1 }])));

  type Show = "all" | "new" | "none" | "not";
  let show = $state<Show>("all");
  let find = $state("");
  const LIMIT = 500;

  let rows = $derived.by(() => {
    const want = find.trim().toUpperCase();
    return view.qsos
      .map((q, i) => ({ q, n: i + 1, steps: trace.get(q.id) ?? [] }))
      .filter(({ q, steps }) => {
        if (want && !q.call.includes(want) && !steps.some((s) => s.value?.toUpperCase().includes(want))) return false;
        const counts = !q.dupe && !q.invalid;
        if (show === "new") return steps.some((s) => s.value && s.first == null);
        if (show === "none") return counts && !steps.some((s) => s.value);
        if (show === "not") return !counts;
        return true;
      });
  });

  const time = (t: string) => `${t.slice(11, 16)}Z`;
  function had(id: number | null) {
    const h = id == null ? null : byId.get(id);
    return h ? `#${h.n} ${h.q.call}` : "earlier";
  }
</script>

<Modal title="Multipliers, contact by contact" {onclose} huge>
  <div class="bar">
    <div class="shows" role="radiogroup" aria-label="Which contacts">
      <label><input type="radio" bind:group={show} value="all" /> All</label>
      <label title="The contacts that brought a new multiplier"><input type="radio" bind:group={show} value="new" /> New mults</label>
      <label title="Contacts that count but gave no multiplier at all: check the exchange"><input type="radio" bind:group={show} value="none" /> Gave none</label>
      <label title="Dupes and contacts that don't count, and why"><input type="radio" bind:group={show} value="not" /> Not counted</label>
    </div>
    <input class="find mono" bind:value={find} placeholder="Call or multiplier" aria-label="Find a call or multiplier" />
    <span class="muted small">{rows.length.toLocaleString()} contact{rows.length === 1 ? "" : "s"}</span>
  </div>
  {#if error}
    <p class="bad">{error}</p>
  {:else if !kinds.length && trace.size}
    <p class="muted">This contest has no multipliers: every contact counts for its points alone.</p>
  {:else}
    <div class="scroll">
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>Time</th>
            <th>Call</th>
            <th>Band</th>
            <th>Received</th>
            {#each kinds as k (k)}<th>{k}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each rows.slice(0, LIMIT) as { q, n, steps } (q.id)}
            <tr class:not={q.dupe || q.invalid}>
              <td class="muted">{n}</td>
              <td class="mono">{time(q.time)}</td>
              <td class="mono"><b>{q.call}</b></td>
              <td>{q.band} {q.mode}</td>
              <td class="mono">{q.rcvd_exch || q.rcvd_nr}</td>
              {#if q.dupe}
                <td colspan={Math.max(1, kinds.length)} class="why">Dupe: counts for nothing</td>
              {:else if q.invalid}
                <td colspan={Math.max(1, kinds.length)} class="why">Doesn't count: {q.invalid}</td>
              {:else}
                {#each steps as s, i (i)}
                  <td>
                    {#if !s.value}
                      <span class="muted" title="This contact gives nothing towards it: not in the exchange, or not one that counts">—</span>
                    {:else if s.first == null}
                      <span class="new" title="A new multiplier">{s.value} <b>NEW</b></span>
                    {:else}
                      <span class="muted" title="Already counted: first by {had(s.first)}">{s.value} · {had(s.first)}</span>
                    {/if}
                  </td>
                {/each}
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
      {#if rows.length > LIMIT}<p class="muted small">The first {LIMIT} shown: find a call or multiplier for the rest.</p>{/if}
    </div>
  {/if}

  {#snippet footer()}
    <button class="primary" onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    margin-bottom: 8px;
  }
  .shows {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
  }
  .find {
    width: 14em;
  }
  .scroll {
    overflow: auto;
    max-height: 65vh;
  }
  table {
    border-collapse: collapse;
    font-size: 0.85rem;
    width: 100%;
  }
  th,
  td {
    text-align: left;
    padding: 3px 8px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--panel);
  }
  tr.not td {
    opacity: 0.7;
  }
  .why {
    color: var(--bad);
  }
  .new {
    color: var(--ok);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.8rem;
  }
  .bad {
    color: var(--bad);
  }
</style>
