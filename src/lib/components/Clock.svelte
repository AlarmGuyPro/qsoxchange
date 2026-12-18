<script lang="ts">
  import { onMount } from "svelte";
  import { clockText, zoneLabel } from "$lib/api";
  import { setLocalTime, timeZone } from "$lib/timezone.svelte";
  import { newYearUtc } from "$lib/festive";

  // Own timer so a once-a-second tick does not re-render the rest of the app.
  let now = $state(new Date());
  onMount(() => {
    const id = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(id);
  });

  /** On 31 December (UTC), the time left to 0000Z on New Year's Day. */
  let toNewYear = $derived.by(() => {
    const at = newYearUtc(now);
    if (at === null) return "";
    const left = Math.max(0, Math.floor((at - now.getTime()) / 1000));
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${pad(Math.floor(left / 3600))}:${pad(Math.floor(left / 60) % 60)}:${pad(left % 60)}`;
  });
</script>

<button
  class="clock mono"
  onclick={() => setLocalTime(!timeZone.local)}
  title="Click to show times in {timeZone.local ? 'UTC' : 'local time'}. Logs and exports are always UTC."
>
  {clockText(now)} {zoneLabel()}
</button>
{#if toNewYear}
  <span class="newyear mono" title="Time left to 0000Z on New Year's Day">🎆 {toNewYear} to {now.getUTCFullYear() + 1}</span>
{/if}

<style>
  .clock {
    font-size: 1.05rem;
    background: none;
    box-shadow: none;
    border: none;
    padding: 0;
    color: inherit;
    cursor: pointer;
  }
  .newyear {
    margin-left: 0.6em;
    font-size: 0.8rem;
    color: var(--accent);
    white-space: nowrap;
  }
  /* It sits on the LCD readout: no button hover or press shading. */
  .clock:hover:not(:disabled),
  .clock:active {
    background: none;
    box-shadow: none;
  }
</style>
