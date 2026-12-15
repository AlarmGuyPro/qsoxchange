<script lang="ts">
  import { onMount } from "svelte";
  import { api, type LogView } from "$lib/api";
  import { parkRefs } from "$lib/exchange";
  import { SOTA_NEEDED, summitProgress } from "$lib/summit";

  /** A strip over the logging screen that says what you're doing in this log: activating a park or summit (with
   * today's count toward it), or hunting and chasing from an everyday log. Contest logs have none. */
  let { view }: { view: LogView } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const id = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(id);
  });
  let today = $derived(new Date(now).toISOString().slice(0, 10));

  let rules = $derived(view.contest.number_rules);
  let parks = $derived(rules === "pota" ? parkRefs(view.setup.sent_number) : []);
  let summit = $derived(rules === "sota" ? view.setup.sent_number.trim().toUpperCase() : "");

  /** The first park's name, from the park list on this computer. */
  let parkName = $state("");
  $effect(() => {
    const first = parks[0];
    parkName = "";
    if (first) api.parkLookup([first]).then((i) => (parkName = i[0]?.name ?? "")).catch(() => {});
  });

  /** Today's contacts toward the first POTA park's ten (WWFF counts over all days, in its panel). */
  let parkCount = $derived(
    parks.length
      ? view.qsos.filter((q) => !q.dupe && q.time.startsWith(today) && parkRefs(q.sent_exch).includes(parks[0])).length
      : 0,
  );
  let summitCount = $derived(summit ? (summitProgress(view.qsos, today).find((p) => p.summit === summit)?.stations ?? 0) : 0);
</script>

{#if rules === "pota" || rules === "sota"}
  {@const n = rules === "pota" ? parkCount : summitCount}
  {@const need = rules === "pota" ? 10 : SOTA_NEEDED}
  <div class="banner activating" role="status">
    <strong>Activating</strong>
    {#if rules === "pota"}
      <span class="mono">{parks.join(", ") || "no park set"}</span>{#if parkName}<span>{parkName}</span>{/if}
    {:else}
      <span class="mono">{summit || "no summit set"}</span>
    {/if}
    <span class="count" class:done={n >= need}>{n} of {need} today{n >= need ? " · activated" : ""}</span>
    <span class="aside">Their {rules === "pota" ? "park" : "summit"} in the box makes it {rules === "pota" ? "park-to-park" : "summit-to-summit"}</span>
  </div>
{:else if view.contest.general}
  <div class="banner hunting" role="status">
    <strong>Everyday log</strong>
    <span>Hunting and chasing: a park or summit added to a contact counts toward your hunter awards</span>
    {#if view.setup.station.locator}<span class="aside mono">from {view.setup.station.locator}</span>{/if}
  </div>
{/if}

<style>
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 14px;
    padding: 6px 12px;
    border-radius: 6px;
    font-size: 0.9rem;
    border: 1px solid;
  }
  .banner strong {
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .activating {
    border-color: color-mix(in srgb, var(--good, #4caf50) 60%, transparent);
    background: color-mix(in srgb, var(--good, #4caf50) 14%, var(--panel));
  }
  .activating strong,
  .count.done {
    color: var(--good, #4caf50);
  }
  .hunting {
    border-color: color-mix(in srgb, #4a90d9 60%, transparent);
    background: color-mix(in srgb, #4a90d9 14%, var(--panel));
  }
  .hunting strong {
    color: #6aa9ec;
  }
  .count {
    font-weight: 600;
  }
  .aside {
    margin-left: auto;
    color: var(--label);
    font-size: 0.8rem;
  }
</style>
