<script lang="ts">
  import type { ContestDef } from "$lib/api";
  import { hm, periodAt } from "$lib/contestinfo";

  /** For contests run in operating periods or time blocks (the NZART and WIA field days, Trans-Tasman, the Memorial and
   * Sangster): the period or block you're in and the time left, or the break and when the next period starts; and,
   * where each block lets stations be worked again, when that is. */
  let { contest, startIso }: { contest: ContestDef; startIso: string } = $props();

  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(t);
  });
  let start = $derived(Date.parse(startIso));
  let period = $derived(periodAt(contest, start, now));
  /** The block within a period (JWMFD: each hour inside its two periods). */
  let block = $derived(contest.sessions.length && contest.blocks ? periodAt({ ...contest, sessions: [] }, start, now) : null);
  let reworkByBlock = $derived(contest.rework.kind === "block");
  const z = (t: number) => `${new Date(t).toISOString().slice(11, 16)}Z`;
</script>

{#if period}
  <p class="period" class:brk={period.kind === "break"} role="status">
    {#if period.kind === "break"}
      Break: period {period.index} of {period.count} starts in <b>{hm(period.until - now)}</b> ({z(period.until)})
    {:else}
      {period.kind === "session" ? "Period" : contest.blocks?.minutes === 60 ? "Hour" : "Block"}
      {period.index} of {period.count}: <b>{hm(period.until - now)}</b> left
      {#if period.kind === "block" && reworkByBlock}<span class="muted">· each station again in the next</span>{/if}
    {/if}
  </p>
  {#if block && period.kind === "session"}
    <p class="period">
      {contest.blocks?.minutes === 60 ? "Hour" : "Block"} {block.index} of {block.count}: <b>{hm(block.until - now)}</b> left
      {#if reworkByBlock}<span class="muted">· each station again in the next</span>{/if}
    </p>
  {/if}
{/if}

<style>
  .period {
    margin: 2px 0 0;
    font-size: 0.82rem;
  }
  .period b {
    font-family: ui-monospace, Menlo, monospace;
    color: var(--accent);
  }
  .period.brk {
    color: var(--warn);
  }
</style>
