<script lang="ts" module>
  /** The log whose program was last shown first: kept across the list being closed and opened again (another tab,
   * the other spots), so a program chosen by hand stays until another log is opened. */
  let preferredFor = "";
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText, type ParkSpot } from "$lib/api";
  import { bandOfKhz } from "$lib/bands";

  /** Activators on the air now, from POTA's and ParksnPeaks' spots: click one to tune to it and fill in its call
   * (and its park, in a park log). Refreshed each minute while it's shown; it needs the internet. */
  let {
    band = "",
    worked,
    onwork,
    prefer,
    logId,
  }: {
    /** The entry line's band, for "my band only". */
    band?: string;
    /** Whether a park is one worked before (for hunters): marked NEW otherwise. */
    worked?: (reference: string) => boolean;
    onwork: (spot: ParkSpot) => void;
    /** The program the log is an activation of (POTA, SOTA): shown first when the log changes. */
    prefer?: Filter["program"];
    /** The log it's for: its program is shown first once for each log opened. */
    logId?: string | number;
  } = $props();

  const FILTER_KEY = "qsoxchange.parkspots.filter";
  type Filter = { myBand: boolean; program: "" | "POTA" | "WWFF" | "AUSPARKS" | "SIOTA" | "ZLOTA" | "WWBOTA" | "SOTA"; country: string };
  const PROGRAMS = ["POTA", "WWFF", "AUSPARKS", "SIOTA", "ZLOTA", "WWBOTA", "SOTA"];
  function savedFilter(): Filter {
    try {
      const f = JSON.parse(localStorage.getItem(FILTER_KEY) ?? "{}");
      return {
        myBand: !!f.myBand,
        program: PROGRAMS.includes(f.program) ? f.program : "",
        country: typeof f.country === "string" ? f.country : "",
      };
    } catch {
      return { myBand: false, program: "", country: "" };
    }
  }

  /** The country a park is in, from its reference: POTA's country code (AU-1961, JP-0123, US-4567), or WWFF's
   *  prefix without the FF (VKFF-0123), put with POTA's code for the same country so a country is listed once. POTA's
   *  older prefixes (VK-, JA-) are put there too. */
  const AS_ISO: Record<string, string> = {
    VK: "AU", ZL: "NZ", W: "US", N: "US", JA: "JP", K: "US", VE: "CA", DL: "DE", F: "FR", I: "IT", EA: "ES", PA: "NL", ON: "BE",
    OE: "AT", G: "GB", HB: "CH", SP: "PL", OK: "CZ", OM: "SK", HA: "HU", S5: "SI", "9A": "HR", YO: "RO", LZ: "BG",
    SV: "GR", OH: "FI", SM: "SE", LA: "NO", OZ: "DK", CT: "PT", XE: "MX", PY: "BR", ZS: "ZA", DU: "PH", HL: "KR",
    BV: "TW", "9M": "MY", "4X": "IL", HS: "TH", BY: "CN", EI: "IE", GM: "GB", GW: "GB", GI: "GB",
  };
  const COUNTRY_NAMES: Record<string, string> = {
    AU: "Australia", NZ: "New Zealand", US: "United States", CA: "Canada", GB: "United Kingdom", IE: "Ireland",
    DE: "Germany", FR: "France", IT: "Italy", ES: "Spain", NL: "Netherlands", BE: "Belgium", AT: "Austria",
    CH: "Switzerland", JP: "Japan", CN: "China", TH: "Thailand", BR: "Brazil", ZA: "South Africa", PL: "Poland",
    CZ: "Czechia", SK: "Slovakia", HU: "Hungary", SI: "Slovenia", HR: "Croatia", RO: "Romania", BG: "Bulgaria",
    GR: "Greece", FI: "Finland", SE: "Sweden", NO: "Norway", DK: "Denmark", PT: "Portugal", MX: "Mexico",
    PH: "Philippines", KR: "South Korea", TW: "Taiwan", MY: "Malaysia", IL: "Israel", ID: "Indonesia", IN: "India",
    SG: "Singapore", HK: "Hong Kong", VN: "Vietnam", AR: "Argentina", CL: "Chile", CO: "Colombia", PE: "Peru",
    UY: "Uruguay", PR: "Puerto Rico", UA: "Ukraine", LT: "Lithuania", LV: "Latvia", EE: "Estonia", IS: "Iceland",
    TR: "Turkey", EG: "Egypt", KE: "Kenya", NA: "Namibia", FJ: "Fiji", PG: "Papua New Guinea", NC: "New Caledonia",
  };
  function countryOf(reference: string): string {
    // ZLOTA's places are New Zealand's; a bunker's country is its scheme's prefix (B/G-2055: G, the UK).
    if (/^ZL[PIHBVL]\//i.test(reference)) return "NZ";
    // A summit's country is its association's prefix (VK2/CW-001: VK; W4C/CM-001: W, the US).
    const summit = /^(\d?[A-Z]+)\d*[A-Z]?\/[A-Z0-9]{2}-\d{3}$/i.exec(reference.trim());
    if (summit) return AS_ISO[summit[1].toUpperCase()] ?? summit[1].toUpperCase();
    const bunker = /^B\/([A-Z0-9]{1,3})-/i.exec(reference);
    if (bunker) return AS_ISO[bunker[1].toUpperCase()] ?? bunker[1].toUpperCase();
    const m = /^([A-Z0-9]+?)(FF)?-/i.exec(reference.trim().toUpperCase());
    if (!m) return "";
    return AS_ISO[m[1]] ?? m[1];
  }
  const countryLabel = (c: string) => (COUNTRY_NAMES[c] ? `${COUNTRY_NAMES[c]} (${c})` : c);
  let filter = $state<Filter>(savedFilter());
  // A new log that's an activation: its own program first, once (the list can still be changed, and the change is
  // kept while that log is open).
  $effect(() => {
    if (prefer === undefined) return;
    const key = `${logId ?? ""}|${prefer}`;
    if (key === preferredFor) return;
    preferredFor = key;
    filter.program = prefer;
  });
  $effect(() => {
    const text = JSON.stringify(filter);
    try {
      localStorage.setItem(FILTER_KEY, text);
    } catch {
      // Not kept: it lasts until QSOXchange closes.
    }
  });

  let spots = $state<ParkSpot[]>([]);
  let error = $state("");
  let loaded = $state(false);
  let now = $state(Date.now());

  let fetchedAt = 0;
  async function refresh() {
    // Not while QSOXchange is minimised or out of sight: it looks again when it's back.
    if (document.hidden) return;
    fetchedAt = Date.now();
    try {
      spots = await api.parkSpots();
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      loaded = true;
      now = Date.now();
    }
  }
  onMount(() => {
    refresh();
    // ParksnPeaks asks for no more than once a minute.
    const id = setInterval(refresh, 60_000);
    const back = () => {
      if (!document.hidden && Date.now() - fetchedAt > 60_000) refresh();
    };
    document.addEventListener("visibilitychange", back);
    const tick = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      clearInterval(id);
      clearInterval(tick);
      document.removeEventListener("visibilitychange", back);
    };
  });

  let shown = $derived(
    spots.filter(
      (s) =>
        (!filter.program || s.program === filter.program) &&
        (!filter.myBand || !band || bandOfKhz(s.freq_khz) === band) &&
        (!filter.country || countryOf(s.reference) === filter.country),
    ),
  );
  /** The countries with spots now, busiest first, and the one chosen even if it has none just now. */
  let countries = $derived.by(() => {
    const count = new Map<string, number>();
    for (const s of spots) {
      const c = countryOf(s.reference);
      if (c) count.set(c, (count.get(c) ?? 0) + 1);
    }
    if (filter.country && !count.has(filter.country)) count.set(filter.country, 0);
    return [...count].sort((a, b) => b[1] - a[1] || countryLabel(a[0]).localeCompare(countryLabel(b[0])));
  });
  const age = (t: string) => {
    const m = Math.max(0, Math.round((now - new Date(t).getTime()) / 60_000));
    return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h`;
  };
</script>

<section>
  <div class="head">
    <h3>Park spots</h3>
    <span class="muted small">{shown.length}{shown.length !== spots.length ? ` of ${spots.length}` : ""}</span>
  </div>
  <div class="filters">
    <label class="check" title="Only the spots on the entry line's band"><input type="checkbox" bind:checked={filter.myBand} /> {band || "My band"}</label>
    <select bind:value={filter.program} aria-label="Which program">
      <option value="">All programs</option>
      <option value="POTA">POTA</option>
      <option value="WWFF">WWFF (VKFF)</option>
      <option value="AUSPARKS">AUSParks</option>
      <option value="SIOTA">SiOTA</option>
      <option value="ZLOTA">ZLOTA</option>
      <option value="WWBOTA">WWBOTA (bunkers)</option>
      <option value="SOTA">SOTA (summits, from ParksnPeaks)</option>
    </select>
    <select bind:value={filter.country} aria-label="Which country" title="Only the parks in one country">
      <option value="">All countries</option>
      {#each countries as [c, n] (c)}<option value={c}>{countryLabel(c)} · {n}</option>{/each}
    </select>
    <button class="refresh" onclick={refresh} title="Look for new spots now">↻</button>
  </div>
  {#if error && !spots.length}
    <p class="muted small">Can't reach the spots: {error}</p>
  {:else if !loaded}
    <p class="muted small">Looking for spots…</p>
  {/if}
  <ul>
    {#each shown.slice(0, 60) as s (`${s.activator}|${s.reference}|${s.time}`)}
      {@const isNew = worked && !worked(s.reference)}
      <li>
        <button
          onclick={() => onwork(s)}
          title="{s.activator} at {s.reference}{s.park_name ? ` (${s.park_name})` : ''}, {s.freq_khz.toFixed(1)} kHz {s.mode}{s.comments
            ? `: ${s.comments}`
            : ''} · spotted by {s.spotter} on {s.source}. Click to tune and fill in."
        >
          <span class="age muted">{age(s.time)}</span>
          <span class="call mono">{s.activator}</span>
          <span class="freq mono">{s.freq_khz.toFixed(1)}</span>
          <span class="mode muted">{s.mode}</span>
          <span class="ref mono" class:new={isNew}>{s.reference}</span>
          <span class="name muted">{s.park_name}</span>
          {#if isNew}<span class="newtag">NEW</span>{/if}
        </button>
      </li>
    {:else}
      {#if loaded && !error}<li class="muted small">No spots{filter.myBand || filter.program || filter.country ? " here" : ""} right now.</li>{/if}
    {/each}
  </ul>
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
    gap: 4px;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent);
  }
  .filters {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 0.75rem;
  }
  .filters select {
    font-size: 0.75rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .refresh {
    margin-left: auto;
    font-size: 0.75rem;
    padding: 0 6px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 320px;
    overflow: auto;
  }
  li button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: grid;
    grid-template-columns: 2.4em 6.5em 5em 3em 6.5em 1fr auto;
    gap: 6px;
    align-items: center;
    padding: 2px 4px;
    font-size: 0.78rem;
    cursor: pointer;
    border-radius: 3px;
  }
  li button:hover,
  li button:focus-visible {
    background: var(--hover);
  }
  .call {
    font-weight: 700;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ref.new {
    color: var(--ok);
    font-weight: 700;
  }
  .newtag {
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--ok);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
    margin: 0;
  }
</style>
