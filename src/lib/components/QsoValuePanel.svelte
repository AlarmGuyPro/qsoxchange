<script lang="ts">
  import type { LogView } from "$lib/api";
  import { qsoValue } from "$lib/qsovalue";

  /** QSO value, as VK Contest Analyzer has it: what the next contact adds to the score, plain or a new multiplier, and
   * so how many plain contacts a new multiplier is worth now. It grows as the contacts do: the time to go hunting
   * multipliers. */
  let { view, band = "" }: { view: LogView; band?: string } = $props();

  let points = $derived(view.score.groups.reduce((n, g) => n + g.points, 0));
  let mults = $derived(view.score.groups.reduce((n, g) => n + g.mults, 0));
  let v = $derived(qsoValue(view.qsos, view.score.total, points, mults, band));
  /** A contact can be two new multipliers at once (a zone and a country) where the contest has more than one kind. */
  let twoKinds = $derived((view.contest.multipliers?.length ?? 0) > 0);
  const plus = (n: number) => `+${Math.round(n).toLocaleString()}`;
</script>

<section>
  <h3>QSO value</h3>
  {#if !v}
    <p class="muted small">Once there are contacts and multipliers: what the next contact is worth.</p>
  {:else}
    <div class="vals">
      <div class="val" title="What a contact that isn't a new multiplier adds to the score: its {v.points.toFixed(1)} points times your {mults} multipliers">
        <b>{plus(v.plain)}</b><span>Plain QSO</span>
      </div>
      <div class="val mult" title="What a contact that's a new multiplier adds: its points times all the multipliers, and every point you have times the new one">
        <b>{plus(v.mult)}</b><span>New mult</span>
      </div>
      {#if twoKinds}
        <div class="val" title="A contact that's two new multipliers at once, as a new zone and a new country can be">
          <b>{plus(v.twoMults)}</b><span>Two mults</span>
        </div>
      {/if}
    </div>
    <p class="worth" title="A new multiplier adds as much to the score as this many plain contacts: worth leaving a run for, as it grows">
      A new mult is worth about <b>{v.worth < 10 ? v.worth.toFixed(1) : Math.round(v.worth)}</b> QSOs now
    </p>
    <p class="muted small">
      At {v.points.toFixed(1)} points a contact, the average of your latest {v.band ? `on ${v.band}` : "on all bands"}.
    </p>
  {/if}
</section>

<style>
  /* A tile, as the side panels' others are. */
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 5px;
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
  .vals {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(80px, 1fr));
    gap: 4px;
  }
  .val {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 3px 2px 4px;
    background: var(--readout-bg);
    border: 1px solid var(--readout-border);
    border-radius: var(--radius);
    box-shadow: var(--readout-inset);
    cursor: help;
  }
  .val b {
    font: 700 1.05rem ui-monospace, Menlo, monospace;
    color: var(--readout-fg);
    text-shadow: var(--glow);
  }
  .val.mult b {
    color: var(--accent);
  }
  .val span {
    font-size: 0.58rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--readout-dim);
  }
  .worth {
    font-size: 0.85rem;
  }
  .worth b {
    color: var(--accent);
  }
</style>
