<script lang="ts">
  import { api, type LogView, type MissingMults } from "$lib/api";

  /** Gauges, as VK Contest Analyzer's overview has them: the contest's contacts, score and multipliers, and the
   * countries and zones worked, on dials, each against a scale that grows as they do (or the whole list, for those
   * that have one). */
  let { view }: { view: LogView } = $props();

  let groups = $state<MissingMults[]>([]);
  $effect(() => {
    void view.qsos.length;
    const t = setTimeout(() => api.contestMissing().then((g) => (groups = g)).catch(() => (groups = [])), 700);
    return () => clearTimeout(t);
  });

  /** A round scale above a value: 50, 100, 200, 500, 1000 and so on. */
  function scale(v: number): number {
    for (let m = 50; ; m *= 10) for (const k of [1, 2, 5]) if (m * k >= v * 1.1) return m * k;
  }

  type Gauge = { label: string; value: number; max: number; colour: string; decimals?: number };
  let gauges = $derived.by((): Gauge[] => {
    const s = view.score;
    const all = s.qsos + s.dupes + s.invalid;
    const mults = s.groups.reduce((n, g) => n + g.mults, 0);
    const out: Gauge[] = [
      { label: "Total QSOs", value: all, max: scale(all), colour: "var(--accent)" },
      { label: "Valid QSOs", value: s.qsos, max: scale(s.qsos), colour: "var(--ok)" },
      { label: "Score", value: s.total, max: scale(s.total), colour: "#f0c040" },
      { label: "Mults", value: mults, max: scale(mults), colour: "#ff9f43" },
    ];
    // Countries and zones worked, whatever the contest counts, as VK Contest Analyzer shows them: from the log's
    // valid contacts. A contest that counts them as multipliers has its own gauges for them below, so these give way.
    const counted = view.qsos.filter((q) => !q.qtc && !q.dupe && !q.invalid && q.dxcc != null);
    const countries = new Set(counted.map((q) => q.dxcc)).size;
    const zones = new Set(counted.filter((q) => q.cqz).map((q) => q.cqz)).size;
    const bandCountries = new Set(counted.map((q) => `${q.dxcc}|${q.band}`)).size;
    const listed = new Set(groups.map((g) => g.name));
    if (!listed.has("Countries")) out.push({ label: "Countries", value: countries, max: scale(countries), colour: "#f0c040" });
    if (!listed.has("CQ zones")) {
      out.push({ label: "CQ zones", value: zones, max: 40, colour: "#64b5f6" });
    }
    out.push({ label: "Band countries", value: bandCountries, max: scale(bandCountries), colour: "var(--ok)" });
    if (!listed.has("CQ zones")) out.push({ label: "% zones", value: (zones / 40) * 100, max: 100, colour: "#9aa4b1", decimals: 1 });
    // Each kind of multiplier with a list: worked against all there are (on every band, where they count per band).
    const kinds = new Map<string, { worked: number; total: number; perBand: boolean }>();
    for (const g of groups) {
      const k = kinds.get(g.name) ?? { worked: 0, total: 0, perBand: false };
      k.worked += g.worked;
      k.total += g.total;
      k.perBand ||= !!g.band;
      kinds.set(g.name, k);
    }
    for (const [name, k] of kinds) {
      out.push({ label: k.perBand ? `${name}, by band` : name, value: k.worked, max: Math.max(1, k.total), colour: "#64b5f6" });
      out.push({ label: `% ${name}`, value: (k.worked / Math.max(1, k.total)) * 100, max: 100, colour: "#9aa4b1", decimals: 1 });
    }
    return out;
  });

  // The dial: 240° over the top, from 150° (lower left) clockwise to 30° (lower right).
  const R = 40;
  const CX = 50;
  const CY = 50;
  const START = (150 * Math.PI) / 180;
  const SWEEP = (240 * Math.PI) / 180;
  const at = (a: number, r = R) => [CX + r * Math.cos(a), CY + r * Math.sin(a)] as const;
  function arc(frac: number): string {
    const f = Math.max(0, Math.min(1, frac));
    const [x1, y1] = at(START);
    const [x2, y2] = at(START + f * SWEEP);
    return `M${x1.toFixed(2)},${y1.toFixed(2)} A${R},${R} 0 ${f * 240 > 180 ? 1 : 0} 1 ${x2.toFixed(2)},${y2.toFixed(2)}`;
  }
  const short = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : n.toLocaleString());
</script>

<section>
  <h3>Gauges</h3>
  <div class="grid">
    {#each gauges as g, i (g.label)}
      {@const frac = g.value / g.max}
      <div class="gauge" data-keep={i === 0 ? "" : undefined} title="{g.label}: {g.value.toLocaleString(undefined, { maximumFractionDigits: g.decimals ?? 0 })} of {g.max.toLocaleString()}">
        <svg viewBox="0 0 100 86" aria-hidden="true">
          <path class="track" d={arc(1)} />
          {#if frac > 0.001}<path class="fill" d={arc(frac)} style:stroke={g.colour} style:filter="drop-shadow(0 0 3px {g.colour})" />{/if}
          {#each [0, 0.25, 0.5, 0.75, 1] as t (t)}
            {@const a = START + t * SWEEP}
            {@const [x1, y1] = at(a, R - 13)}
            {@const [x2, y2] = at(a, R - 8)}
            <line class="tick" {x1} {y1} {x2} {y2} />
          {/each}
          <text class="value" x={CX} y={CY + 2} style:fill={g.colour}
            >{g.decimals ? g.value.toFixed(g.decimals) : short(Math.round(g.value))}</text
          >
          <text class="max" x="12" y="84">0</text>
          <text class="max end" x="88" y="84">{short(g.max)}</text>
        </svg>
        <span class="label">{g.label}</span>
      </div>
    {/each}
  </div>
</section>

<style>
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  /* The gauges share the tile's width, as large as it allows (up to a size that still reads as a gauge), and wrap
     to another line when it's narrow. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
  }
  .gauge {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 4px 2px 6px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  svg {
    width: 100%;
    max-width: 230px;
  }
  .track,
  .fill {
    fill: none;
    stroke-width: 9;
  }
  .track {
    stroke: color-mix(in srgb, var(--muted) 22%, transparent);
  }
  .fill {
    stroke-linecap: round;
  }
  .tick {
    stroke: var(--muted);
    stroke-width: 1.2;
  }
  .value {
    font: 700 15px ui-monospace, Menlo, monospace;
    text-anchor: middle;
  }
  .max {
    font: 7px ui-monospace, Menlo, monospace;
    fill: var(--muted);
  }
  .max.end {
    text-anchor: end;
  }
  .label {
    margin-top: 2px;
    font-size: clamp(0.66rem, 0.5rem + 0.5vw, 0.8rem);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    text-align: center;
  }
</style>
