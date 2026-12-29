<script lang="ts">
  import { api, type LogView, type MissingMults, type Spot, type SpotStatus } from "$lib/api";
  import { spotMode } from "$lib/bandplan";
  import { missingMults } from "$lib/contestprogress";
  import { multWorth } from "$lib/whatif";

  /** Missing mults, as VK Contest Analyzer has them: the contest's multipliers not worked yet, on the band you're on
   * where they count per band, with those spotted right now at the top, to click and work. */
  let {
    view,
    spots,
    band = "",
    onspot,
  }: {
    view: LogView;
    spots: Spot[];
    /** The entry line's band. */
    band?: string;
    onspot: (spot: Spot) => void;
  } = $props();

  let groups = $state<MissingMults[]>([]);
  // Looked at again a moment after each contact.
  $effect(() => {
    void view.qsos.length;
    const t = setTimeout(() => missingMults(view).then((g) => (groups = g)).catch(() => (groups = [])), 500);
    return () => clearTimeout(t);
  });

  let kinds = $derived([...new Set(groups.map((g) => g.name))]);
  let kind = $state("");
  let shownKind = $derived(kinds.includes(kind) ? kind : (kinds[0] ?? ""));
  /** The band shown: the entry line's, unless another is picked. */
  let pickedBand = $state("");
  let bands = $derived([...new Set(groups.filter((g) => g.name === shownKind && g.band).map((g) => g.band!))]);
  let shownBand = $derived(bands.includes(pickedBand) ? pickedBand : bands.includes(band) ? band : (bands[0] ?? ""));
  let group = $derived(groups.find((g) => g.name === shownKind && (!g.band || g.band === shownBand)) ?? null);

  // The spots of the last half hour, asked whether each is a new multiplier, and which.
  const RECENT_MS = 30 * 60_000;
  let status = $state(new Map<string, SpotStatus>());
  let recent = $derived.by(() => {
    const cutoff = Date.now() - RECENT_MS;
    const latest = new Map<string, Spot>();
    for (const s of spots) if (s.band && new Date(s.time).getTime() >= cutoff) latest.set(`${s.call}|${s.band}`, s);
    return [...latest.values()];
  });
  $effect(() => {
    void view.qsos.length;
    const list = recent;
    const t = setTimeout(() => {
      api
        .spotStatus(list.map((s) => ({ call: s.call, band: s.band!, mode: spotMode(s.band!, s.freq_khz, s.comment) ?? "", freq_khz: s.freq_khz })))
        .then((got) => (status = new Map(list.map((s, i) => [`${s.call}|${s.band}`, got[i]]))))
        .catch(() => {});
    }, 400);
    return () => clearTimeout(t);
  });

  /** The missing ones spotted now, with the spot to work each: on the band shown, or any band where it doesn't count per band. */
  let spotted = $derived.by(() => {
    const want = new Set(group?.missing.map(([v]) => v) ?? []);
    const out: { value: string; spot: Spot }[] = [];
    for (const s of recent) {
      if (group?.band && s.band !== group.band) continue;
      const st = status.get(`${s.call}|${s.band}`);
      if (!st?.new_mult || st.dupe || st.invalid) continue;
      for (const v of st.mult.split(", ")) if (want.has(v) && !out.some((o) => o.value === v)) out.push({ value: v, spot: s });
    }
    return out;
  });
  let spottedValues = $derived(new Set(spotted.map((s) => s.value)));

  /** What if? One more multiplier now, on the band shown (or the entry line's), against an ordinary contact. */
  let worth = $derived(
    multWorth(
      { formula: view.contest.scoring.formula, scoreGroups: view.contest.score_groups ?? [], groups: view.score.groups },
      group?.band ?? band,
    ),
  );
</script>

<section>
  <h3>Missing mults</h3>
  {#if !groups.length}
    <p class="muted small">This contest's multipliers aren't a list to work through (prefixes, calls or references).</p>
  {:else}
    <div class="pick">
      {#if kinds.length > 1}
        <select bind:value={kind} aria-label="Which multipliers">
          {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
        </select>
      {/if}
      {#if bands.length}
        <select bind:value={pickedBand} aria-label="On which band" title="The entry line's band, unless you pick another">
          {#each bands as b (b)}<option value={b}>{b}{b === band ? " (yours)" : ""}</option>{/each}
        </select>
      {/if}
    </div>
    {#if group}
      <p class="count" data-keep title="Of this kind of multiplier: how many you've worked, of all there are, and how many are still to work">
        {kinds.length > 1 ? "" : `${group.name}${group.band ? ` on ${group.band}` : ""}: `}<b>{group.worked}</b> of {group.total} worked ·
        <b class:done={!group.missing.length}>{group.missing.length}</b> to go
      </p>
      {#if worth && group.missing.length}
        <p class="whatif small" title="What if you worked one now: one more multiplier, with the contact's usual points, against an ordinary contact that brings no new one">
          What if? One more ≈ <b>+{worth.mult.toLocaleString()}</b> points{worth.contacts > 1 ? `, as much as ${worth.contacts} ordinary contacts` : ""}.
        </p>
      {/if}
      {#if spotted.length}
        <ul class="spotted">
          {#each spotted as s (s.value)}
            <li>
              <button onclick={() => onspot(s.spot)} title="Work {s.spot.call} on {s.spot.freq_khz.toFixed(1)} kHz: {s.value}{worth ? `, about +${worth.mult.toLocaleString()} points` : ''}">
                <b>{s.value}</b>
                <span class="mono">{s.spot.call}</span>
                <span class="muted mono">{s.spot.freq_khz.toFixed(1)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else if group.missing.length}
        <p class="muted small">None of these spotted in the last half hour.</p>
      {/if}
      {#if group.missing.length}
        <div class="chips">
          {#each group.missing as [value, name] (value)}
            <span class="chip" class:lit={spottedValues.has(value)} title={name ? `${value}: ${name}` : value}>{value}</span>
          {/each}
        </div>
      {:else}
        <p class="done">✓ All worked{group.band ? ` on ${group.band}` : ""}.</p>
      {/if}
    {/if}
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
  p {
    margin: 0;
  }
  .whatif b {
    color: var(--accent);
  }
  h3 {
    margin: 0 0 2px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .small {
    font-size: 0.8rem;
  }
  .pick {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pick select {
    font-size: 0.8rem;
  }
  .count {
    font-size: 0.85rem;
  }
  .done {
    color: var(--ok);
  }
  .spotted {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .spotted button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 2px 6px;
    border-radius: 3px;
    cursor: pointer;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    font-size: 0.85rem;
  }
  .spotted button:hover,
  .spotted button:focus-visible {
    background: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .spotted b {
    color: var(--accent);
    min-width: 5em;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    max-height: 9.5em;
    overflow: auto;
  }
  .chip {
    font-size: 0.72rem;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 3px;
    color: var(--muted);
  }
  .chip.lit {
    color: var(--accent);
    border-color: var(--accent);
  }
</style>
