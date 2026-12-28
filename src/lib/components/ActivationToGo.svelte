<script lang="ts">
  import { untrack } from "svelte";
  import { api, type LogView } from "$lib/api";
  import { countdown } from "$lib/countdown";
  import { isAusParks, isSiota, parkRefs } from "$lib/exchange";

  /** How far the activation is from counting, a line at the top of a computer's activation tile, as the field view's
   * header has it: "7 to go", "1 on HF" for a SiOTA silo, or a tick once it counts. */
  let { view }: { view: LogView } = $props();

  const sota = $derived(view.contest.number_rules === "sota");
  const mine = $derived(sota ? [view.setup.sent_number] : parkRefs(view.setup.sent_number));
  /** AUSParks' and SiOTA's contacts in every log (their count builds over visits), looked up as contacts are logged. */
  let totals = $state<Record<string, number>>({});
  $effect(() => {
    void view.qsos.length;
    for (const r of untrack(() => mine).filter((r) => isAusParks(r) || isSiota(r))) {
      api
        .parkContactsTotal(r)
        .then((n) => (totals = { ...totals, [r]: n }))
        .catch(() => {});
    }
  });
  let now = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(id);
  });
  const toGo = $derived(countdown(sota ? "sota" : "pota", mine, view.qsos, new Date(now).toISOString().slice(0, 10), totals));
</script>

{#if toGo}
  <p class="togo" class:done={toGo.done} title={toGo.each.map((e) => `${e.ref}: ${e.have} of ${e.need}`).join(" · ")}>
    {#if toGo.done}
      <b>✓</b> The activation counts
    {:else if toGo.hf}
      <b>1</b> more on HF, and it counts
    {:else}
      <b>{toGo.left}</b> to go for a valid activation
    {/if}
  </p>
{/if}

<style>
  .togo {
    margin: 0 0 6px;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--panel-2);
  }
  .togo b {
    font-size: 1.25rem;
    margin-right: 4px;
    color: var(--accent);
  }
  .togo.done b {
    color: var(--ok);
  }
</style>
