<script lang="ts">
  import { api, type ParkInfo } from "$lib/api";
  import { parkProgram, parkRefs, programName, PARK_REF } from "$lib/exchange";

  /** Two-fers and three-fers: for park references typed, the same park in the other programs that aren't there yet (a
   * POTA park's VKFF and AUSParks references, and so on), from the lists kept here, offline. Add puts it in. */
  let { value, onadd }: { value: string; onadd: (reference: string) => void } = $props();

  let twins = $state<ParkInfo[]>([]);
  $effect(() => {
    const refs = parkRefs(value).filter((r) => PARK_REF.test(r));
    // Only for a program not already there.
    const have = new Set(refs.map(parkProgram));
    let current = true;
    Promise.all(refs.map((r) => api.parkTwins(r).catch(() => [])))
      .then((all) => {
        if (!current) return;
        const seen = new Set(refs);
        const programs = new Set<string>();
        twins = all.flat().filter((t) => {
          if (seen.has(t.reference) || have.has(t.program) || programs.has(t.program)) return false;
          seen.add(t.reference);
          programs.add(t.program);
          return true;
        });
      })
      .catch(() => {});
    return () => (current = false);
  });
</script>

{#if twins.length}
  <span class="twin">
    {twins.length + new Set(parkRefs(value)).size > 2 ? "Three-fer?" : "Two-fer?"}
    {#each twins as t (t.reference)}
      <button type="button" onclick={() => onadd(t.reference)} title="Add {t.reference}: {t.name}, the same park in {programName(t.program)}"
        >+ {t.reference}{t.name ? ` ${t.name}` : ""}</button
      >
    {/each}
  </span>
{/if}

<style>
  .twin {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    font-size: 0.75rem;
    color: var(--muted);
  }
  button {
    font-size: 0.72rem;
    padding: 0 6px;
    color: var(--ok);
    border-color: color-mix(in srgb, var(--ok) 50%, var(--border));
  }
</style>
