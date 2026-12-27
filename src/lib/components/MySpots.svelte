<script lang="ts">
  import type { ParkSpot } from "$lib/api";

  /** Who's heard you: your activation's spots, newest first. People's are listed; the RBN's skimmers (CW and the data
   * modes), many a minute, are summed up in a line: how many heard you lately, and the strongest. */
  let {
    spots,
    call,
    error = "",
    loaded = false,
    now,
  }: {
    spots: ParkSpot[];
    /** Your call: your own spots (SPOT) are marked as yours, not someone hearing you. */
    call: string;
    error?: string;
    loaded?: boolean;
    now: number;
  } = $props();

  /** VK2XYZ/P is VK2XYZ. */
  const base = (c: string) => c.toUpperCase().split("/").sort((a, b) => Number(/\d/.test(b)) - Number(/\d/.test(a)) || b.length - a.length)[0] ?? "";
  const isMe = (s: ParkSpot) => base(s.spotter) === base(call);
  const isRbn = (s: ParkSpot) => s.source.toUpperCase() === "RBN" || /^RBN\b/i.test(s.comments);
  const ago = (t: string) => {
    const m = Math.max(0, Math.round((now - new Date(t).getTime()) / 60_000));
    return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`;
  };
  const people = $derived(spots.filter((s) => !isRbn(s)).slice(0, 12));
  /** The skimmers that heard you in the last half hour: each once, by its best. */
  const rbn = $derived.by(() => {
    const best = new Map<string, number>();
    for (const s of spots) {
      if (!isRbn(s) || now - new Date(s.time).getTime() > 30 * 60_000) continue;
      const db = Number(/(-?\d+)\s*dB/i.exec(s.comments)?.[1] ?? NaN);
      const who = s.spotter.replace(/-#$/, "");
      best.set(who, Math.max(best.get(who) ?? -99, Number.isNaN(db) ? -99 : db));
    }
    return [...best].sort((a, b) => b[1] - a[1]);
  });
</script>

<section class="mine" aria-label="Your spots">
  <h3>Who's heard you</h3>
  {#if rbn.length}
    <p class="rbn">
      📡 <b>{rbn.length}</b> RBN skimmer{rbn.length === 1 ? "" : "s"} in the last 30 min{rbn[0][1] > -99 ? `, best ${rbn[0][1]} dB at ${rbn[0][0]}` : ""}
    </p>
  {/if}
  {#if people.length}
    <ul>
      {#each people as s (`${s.time}|${s.spotter}|${s.reference}`)}
        <li>
          <span class="when mono muted">{ago(s.time)}</span>
          <span class="who mono">{s.spotter}</span>{#if isMe(s)}<span class="muted">(you)</span>{/if}
          <span class="what mono muted">{(s.freq_khz / 1000).toFixed(3)} {s.mode}</span>
          {#if s.comments}<span class="said">{s.comments}</span>{/if}
        </li>
      {/each}
    </ul>
  {:else if !rbn.length}
    <p class="muted">
      {#if error}Can't see your spots: {error}{:else if !loaded}Looking for your spots…{:else}No spots of you yet: SPOT puts
        you on POTA and ParksnPeaks.{/if}
    </p>
  {/if}
</section>

<style>
  .mine {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--panel-2);
  }
  h3 {
    margin: 0;
    font-size: 0.95rem;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    align-items: baseline;
  }
  .when {
    min-width: 3.2em;
  }
  .who {
    font-weight: 700;
  }
  .said {
    flex-basis: 100%;
    padding-left: 3.6em;
    font-size: 0.85rem;
  }
  .rbn,
  .muted {
    margin: 0;
  }
  .muted {
    color: var(--muted);
  }
</style>
