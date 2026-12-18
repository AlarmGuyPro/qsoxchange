<script lang="ts">
  import { onMount } from "svelte";
  import PopOutButton from "./PopOutButton.svelte";
  import { api, errorText, type BandCondition, type Conditions } from "$lib/api";

  let {
    locator = "",
    band = "",
    onband,
    onpopout,
  }: {
    /** The station's grid square, to tell whether it's day or night there. */
    locator?: string;
    /** The band on the entry line, outlined. */
    band?: string;
    /** A band clicked: go there. */
    onband?: (band: string) => void;
    /** Pop this panel out into its own window; none when it already is. */
    onpopout?: () => void;
  } = $props();

  /** The bands that can be shown, with the group of the feed's forecast each belongs to. HamQSL forecasts 80m to
   *  10m in pairs; 60m sits inside its 80m–40m pair, and 160m and 6m have no forecast but are there to click to. */
  const BANDS: { band: string; group: string }[] = [
    { band: "160m", group: "" },
    { band: "80m", group: "80m-40m" },
    { band: "60m", group: "80m-40m" },
    { band: "40m", group: "80m-40m" },
    { band: "30m", group: "30m-20m" },
    { band: "20m", group: "30m-20m" },
    { band: "17m", group: "17m-15m" },
    { band: "15m", group: "17m-15m" },
    { band: "12m", group: "12m-10m" },
    { band: "10m", group: "12m-10m" },
    { band: "6m", group: "" },
  ];
  const DEFAULT_SHOWN = ["80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m"];

  /** The bands chosen to be shown, kept on this computer (the pop-out window shares them). */
  const SHOWN_KEY = "qsoxchange.conditions.bands";
  function savedShown(): string[] {
    try {
      const saved = JSON.parse(localStorage.getItem(SHOWN_KEY) ?? "null");
      if (Array.isArray(saved) && saved.length) return saved.filter((b) => BANDS.some((x) => x.band === b));
    } catch {
      // No storage, or nothing usable in it: the usual bands.
    }
    return DEFAULT_SHOWN;
  }
  let shown = $state<string[]>(savedShown());
  let picking = $state(false);
  let visible = $derived(BANDS.filter((b) => shown.includes(b.band)));

  function toggleShown(b: string) {
    const next = shown.includes(b) ? shown.filter((x) => x !== b) : [...shown, b];
    if (!next.length) return;
    shown = next;
    try {
      localStorage.setItem(SHOWN_KEY, JSON.stringify(next));
    } catch {
      // Kept for this session only.
    }
  }

  let conditions = $state<Conditions | null>(null);
  let fetched = $state<string | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function load(action: typeof api.conditionsStatus) {
    busy = true;
    try {
      const status = await action();
      conditions = status.conditions;
      fetched = status.fetched;
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    load(api.conditionsStatus);
    // The app refreshes the feed every few hours; pick that up, and look again
    // soon while there's nothing yet (a first run is still downloading it).
    const timer = setInterval(() => load(api.conditionsStatus), 10 * 60_000);
    const early = setInterval(() => {
      if (!conditions) load(api.conditionsStatus);
    }, 20_000);
    return () => {
      clearInterval(timer);
      clearInterval(early);
    };
  });

  /** The station's longitude from its grid square, else the computer's time zone. */
  function longitude(loc: string): number {
    const m = /^([A-R]{2})(\d\d)?([A-X]{2})?/i.exec(loc.trim());
    if (!m) return -new Date().getTimezoneOffset() / 4;
    const [f, sq, sub] = [m[1].toUpperCase(), m[2], m[3]?.toUpperCase()];
    let lon = (f.charCodeAt(0) - 65) * 20 - 180;
    if (sq) lon += Number(sq[0]) * 2;
    if (sub) lon += ((sub.charCodeAt(0) - 65) * 5) / 60;
    // The middle of the square, when only part of the locator is given.
    return lon + (sub ? 2.5 / 60 : sq ? 1 : 10);
  }

  /** Day, by the sun's time at the station (6 am to 6 pm). */
  function isDay(now: Date): boolean {
    const hours = (now.getUTCHours() + now.getUTCMinutes() / 60 + longitude(locator) / 15 + 24) % 24;
    return hours >= 6 && hours < 18;
  }

  let now = $state(new Date());
  $effect(() => {
    const timer = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(timer);
  });

  /** Which forecast is shown: the one for it being day or night here, unless chosen. */
  let chosen = $state<"day" | "night" | null>(null);
  let period = $derived(chosen ?? (isDay(now) ? "day" : "night"));

  function rating(group: string, time: string): BandCondition["rating"] | null {
    return conditions?.bands.find((b) => b.bands === group && b.time === time)?.rating ?? null;
  }

  const LETTER = { Good: "G", Fair: "F", Poor: "P" } as const;

  /** K index: 0–2 quiet, 3 unsettled, 4 active, 5 and up a storm. */
  let kClass = $derived.by(() => {
    const k = Number(conditions?.k_index);
    return Number.isNaN(k) ? "" : k <= 2 ? "good" : k === 3 ? "fair" : "poor";
  });
  let aClass = $derived.by(() => {
    const a = Number(conditions?.a_index);
    return Number.isNaN(a) ? "" : a < 8 ? "good" : a < 16 ? "fair" : "poor";
  });

  function chipTitle(b: { band: string; group: string }): string {
    const day = rating(b.group, "day");
    const night = rating(b.group, "night");
    if (!b.group) return `${b.band}: HamQSL has no forecast for it. Click to go to ${b.band}.`;
    return `${b.band}: ${day ?? "no forecast"} by day, ${night ?? "no forecast"} by night (forecast for ${b.group}). Click to go to ${b.band}.`;
  }

  let updated = $derived(conditions?.updated.replace(/ GMT$/, "Z") ?? "");
</script>

<section>
  <div class="head">
    <h3>Conditions</h3>
    <button class="link" onclick={() => load(api.conditionsDownload)} disabled={busy} title="Download the latest from HamQSL (N0NBH)">
      {busy ? "…" : "↻"}
    </button>
    {#if conditions}
      <button class="link" class:on={picking} onclick={() => (picking = !picking)} aria-expanded={picking} title="Choose the bands shown">
        Bands
      </button>
    {/if}
    {#if onpopout}<PopOutButton onclick={onpopout} />{/if}
  </div>

  {#if error}
    <p class="bad">{error}</p>
  {:else if !conditions && !busy}
    <p class="muted">No data yet. ↻ downloads it from HamQSL.</p>
  {/if}

  {#if conditions}
    <div class="solar">
      <span class="tile" title="Solar flux index: the sun's 10.7 cm radio noise. Higher opens the upper bands; 100 or more is good for 15m and 10m.">
        <b class="mono">{conditions.solar_flux}</b><i>SFI</i>
      </span>
      <span class="tile" title="Sunspot number">
        <b class="mono">{conditions.sunspots}</b><i>SSN</i>
      </span>
      <span class="tile {aClass}" title="A index: the day's geomagnetic disturbance. Under 8 is quiet, over 16 is disturbed.">
        <b class="mono">{conditions.a_index}</b><i>A</i>
      </span>
      <span class="tile {kClass}" title="K index: disturbance in the last 3 hours, 0 to 9. 0 to 2 is quiet, 3 unsettled, 4 or more active, 5 or more a storm: HF fades.">
        <b class="mono">{conditions.k_index}</b><i>K</i>
      </span>
    </div>

    <div class="period" role="group" aria-label="Forecast for">
      {#each ["day", "night"] as const as t (t)}
        <button
          class:on={period === t}
          aria-pressed={period === t}
          onclick={() => (chosen = chosen === t ? null : t)}
          title={chosen === t ? "Back to following the time of day here" : t === (isDay(now) ? "day" : "night") ? "It's " + t + " at your station" : `Show the ${t} forecast`}
        >
          {t === "day" ? "Day" : "Night"}{#if t === (isDay(now) ? "day" : "night")}<i> · now</i>{/if}
        </button>
      {/each}
    </div>

    {#if picking}
      <div class="pick" role="group" aria-label="Bands shown">
        {#each BANDS as b (b.band)}
          <label class:off={!shown.includes(b.band)}>
            <input type="checkbox" checked={shown.includes(b.band)} disabled={shown.length === 1 && shown.includes(b.band)} onchange={() => toggleShown(b.band)} />
            {b.band}
          </label>
        {/each}
      </div>
    {/if}

    <div class="bands" style="grid-template-columns: repeat({visible.length}, 1fr)">
      {#each visible as b (b.band)}
        {@const r = rating(b.group, period)}
        <button
          class="band {r?.toLowerCase() ?? 'none'}"
          class:here={b.band === band}
          title={chipTitle(b)}
          onclick={() => onband?.(b.band)}
        >
          <span class="name">{b.band.replace(/m$/, "")}</span>
          <span class="rate">{r ? LETTER[r] : "–"}</span>
        </button>
      {/each}
    </div>
    <p class="key">
      <span class="good">G</span> good · <span class="fair">F</span> fair · <span class="poor">P</span> poor, by the
      {period} forecast
    </p>

    <p class="detail" title="Geomagnetic field, signal noise, X-ray flux, solar wind speed and the interplanetary field's north-south part (Bz; strongly negative means a disturbance)">
      {conditions.geomagnetic} · noise {conditions.noise} · X-ray {conditions.xray} · wind {conditions.solar_wind} km/s · Bz {conditions.bz}
    </p>
    <p class="muted small" title={fetched ? `Downloaded ${new Date(fetched).toLocaleString()}` : ""}>HamQSL (N0NBH), {updated}</p>
  {/if}
</section>

<style>
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .head .link {
    margin-left: auto;
  }
  .link {
    all: unset;
    cursor: pointer;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .link:hover {
    color: var(--fg);
  }
  p {
    margin: 2px 0;
    font-size: 0.85rem;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.7rem;
  }
  .bad {
    color: var(--bad);
  }
  .solar {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 2px 0 3px;
    background: var(--readout-bg);
    border: 1px solid var(--readout-border);
    border-radius: var(--radius);
    box-shadow: var(--readout-inset);
    cursor: help;
  }
  .tile b {
    font-size: 1.15rem;
    line-height: 1.2;
    color: var(--readout-fg);
    text-shadow: var(--glow);
  }
  .tile i {
    font-style: normal;
    font-size: 0.6rem;
    letter-spacing: 0.08em;
    color: var(--readout-dim);
  }
  .tile.good b {
    color: #6dff9a;
  }
  .tile.fair b {
    color: #f0d85a;
  }
  .tile.poor b {
    color: #ff7a6b;
  }
  /* On the light theme's pale readout, the same meanings in darker inks. */
  :global(:root[data-theme="light"]) .tile.good b {
    color: var(--ok);
  }
  :global(:root[data-theme="light"]) .tile.fair b {
    color: var(--warn);
  }
  :global(:root[data-theme="light"]) .tile.poor b {
    color: var(--bad);
  }
  .period {
    display: flex;
    gap: 2px;
    padding: 2px;
    background: var(--readout-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .period button {
    all: unset;
    flex: 1;
    text-align: center;
    padding: 2px 4px;
    border-radius: 2px;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--muted);
    cursor: pointer;
  }
  .period button:hover {
    color: var(--fg);
  }
  .period button.on {
    background: var(--accent);
    color: var(--panel);
  }
  .period i {
    font-style: normal;
    font-weight: 400;
  }
  .period button:focus-visible,
  .band:focus-visible {
    outline: 2px solid var(--accent);
  }
  .bands {
    display: grid;
    gap: 3px;
  }
  .pick {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    margin-bottom: 4px;
    font-size: 0.75rem;
  }
  .pick label {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    cursor: pointer;
  }
  .pick label.off {
    color: var(--muted);
  }
  .link.on {
    color: var(--accent);
  }
  .band {
    all: unset;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 3px 0 2px;
    border: 1px solid var(--border);
    border-radius: 3px;
    cursor: pointer;
    line-height: 1.15;
  }
  .band .name {
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--fg);
  }
  .band .rate {
    font-size: 0.8rem;
    font-weight: 800;
  }
  .band.good {
    background: color-mix(in srgb, var(--ok) 22%, transparent);
    border-color: var(--ok);
  }
  .band.good .rate {
    color: var(--ok);
  }
  .band.fair {
    background: color-mix(in srgb, var(--warn) 20%, transparent);
    border-color: var(--warn);
  }
  .band.fair .rate {
    color: var(--warn);
  }
  .band.poor {
    background: color-mix(in srgb, var(--bad) 18%, transparent);
    border-color: color-mix(in srgb, var(--bad) 70%, var(--border));
  }
  .band.poor .rate {
    color: var(--bad);
  }
  .band.none .rate {
    color: var(--muted);
  }
  .band:hover {
    filter: brightness(1.25);
  }
  /* The band you're on glows, softly pulsing. */
  .band.here {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    border-color: var(--accent);
    box-shadow:
      0 0 10px 2px color-mix(in srgb, var(--accent) 70%, transparent),
      inset 0 0 6px color-mix(in srgb, var(--accent) 45%, transparent);
    animation: glow 2.2s ease-in-out infinite;
  }
  .band.here .name {
    color: var(--accent);
  }
  @keyframes glow {
    50% {
      box-shadow:
        0 0 16px 4px color-mix(in srgb, var(--accent) 90%, transparent),
        inset 0 0 9px color-mix(in srgb, var(--accent) 65%, transparent);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .band.here {
      animation: none;
    }
  }
  .key {
    font-size: 0.68rem;
    color: var(--muted);
  }
  .key .good {
    color: var(--ok);
    font-weight: 700;
  }
  .key .fair {
    color: var(--warn);
    font-weight: 700;
  }
  .key .poor {
    color: var(--bad);
    font-weight: 700;
  }
  .detail {
    font-size: 0.72rem;
    color: var(--muted);
    cursor: help;
  }
</style>
