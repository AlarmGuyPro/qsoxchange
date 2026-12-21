<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onMount, untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import DxccTimeline from "./DxccTimeline.svelte";
  import { api, errorText, modeClass, type DxccEntity, type QsoRow } from "$lib/api";

  let {
    qsos,
    missing = false,
    onrequest,
    onclose,
  }: {
    qsos: QsoRow[];
    /** Open at the countries worked but not confirmed, with the stations worked in each. */
    missing?: boolean;
    /** Mark a contact's QSL card as asked for, or not. */
    onrequest?: (row: QsoRow, requested: boolean) => void;
    onclose: () => void;
  } = $props();

  /** The bands DXCC counts for the Challenge, 160 to 6 metres (not 60). */
  const BANDS = ["160m", "80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];
  /** 5-Band DXCC: 100 confirmed on each of these. */
  const FIVE_BAND = ["80m", "40m", "20m", "15m", "10m"];
  type ModeKey = "all" | "PH" | "CW" | "DG";
  const MODES: { key: ModeKey; name: string }[] = [
    { key: "all", name: "Mixed" },
    { key: "PH", name: "Phone" },
    { key: "CW", name: "CW" },
    { key: "DG", name: "Data" },
  ];
  /** 0 not worked, 1 worked, 2 confirmed. */
  type Cell = 0 | 1 | 2;

  let entities = $state<DxccEntity[]>([]);
  let loadError = $state("");
  let mode = $state<ModeKey>("all");
  /** One mode within the box chosen (FT8, say, under Data): "" for any. */
  let specific = $state("");
  let band = $state("");
  let show = $state<"all" | "unconfirmed" | "worked" | "unworked">(untrack(() => (missing ? "worked" : "all")));
  let search = $state("");
  /** ARRL takes LoTW and cards; QRZ.com's own confirmations only when asked (and from Show missing, which matches the
   *  DXCC tile's count of every confirmation). */
  let countQrz = $state(untrack(() => missing));
  /** The grid of countries, or how they've added up over time. */
  let show2 = $state<"grid" | "time">("grid");

  onMount(() => {
    api
      .dxccEntities()
      .then((e) => (entities = e))
      .catch((e) => (loadError = errorText(e)));
  });

  const confirmedForDxcc = (r: QsoRow) =>
    r.lotw_rcvd.toUpperCase() === "Y" || r.qsl_rcvd.toUpperCase() === "Y" || (countQrz && r.confirmed);

  /** For each mode class and each mode in the log ("m:FT8"): each country's best (worked or confirmed), overall and by band. */
  let tally = $derived.by(() => {
    const t = new Map<string, { any: Map<number, Cell>; bands: Map<string, Cell> }>();
    for (const m of MODES) t.set(m.key, { any: new Map(), bands: new Map() });
    const raise = <K,>(map: Map<K, Cell>, k: K, c: Cell) => {
      if ((map.get(k) ?? 0) < c) map.set(k, c);
    };
    for (const r of qsos) {
      if (r.dxcc == null || r.qtc) continue;
      const c: Cell = confirmedForDxcc(r) ? 2 : 1;
      for (const key of ["all", modeClass(r.mode), `m:${r.mode.toUpperCase()}`]) {
        let m = t.get(key);
        if (!m) t.set(key, (m = { any: new Map(), bands: new Map() }));
        raise(m.any, r.dxcc, c);
        if (BANDS.includes(r.band)) raise(m.bands, `${r.dxcc}|${r.band}`, c);
      }
    }
    return t;
  });

  let current = $derived(new Set(entities.map((e) => e.dxcc)));
  /** Worked and confirmed current entities, in a mode, overall or on a band. */
  function counts(key: string, onBand = "") {
    const m = tally.get(key) ?? { any: new Map<number, Cell>(), bands: new Map<string, Cell>() };
    let worked = 0;
    let confirmed = 0;
    for (const e of entities) {
      const c = onBand ? (m.bands.get(`${e.dxcc}|${onBand}`) ?? 0) : (m.any.get(e.dxcc) ?? 0);
      if (c >= 1) worked++;
      if (c === 2) confirmed++;
    }
    return { worked, confirmed };
  }

  let total = $derived(entities.length);
  let modeCounts = $derived(new Map(MODES.map((m) => [m.key, counts(m.key)])));
  /** What the table shows: the box chosen, or one mode within it. */
  let key = $derived(specific ? `m:${specific}` : mode);
  /** The modes in the log that count for the box chosen, the commonest first. */
  let modeChoices = $derived.by(() => {
    const n = new Map<string, number>();
    for (const r of qsos) {
      if (r.dxcc == null || r.qtc) continue;
      const m = r.mode.toUpperCase();
      if (mode === "all" || modeClass(m) === mode) n.set(m, (n.get(m) ?? 0) + 1);
    }
    return [...n].sort((a, b) => b[1] - a[1]).map(([m]) => m);
  });
  let bandCounts = $derived(new Map(BANDS.map((b) => [b, counts(key, b)])));
  let mixedBands = $derived(new Map(BANDS.map((b) => [b, counts("all", b)])));
  /** DXCC Challenge: confirmed countries on each band, 160 to 6 metres, added up. */
  let challenge = $derived(BANDS.reduce((n, b) => n + mixedBands.get(b)!.confirmed, 0));
  /** Countries worked that aren't current entities (deleted ones, or numbers from imports). */
  let deleted = $derived([...tally.get("all")!.any.keys()].filter((d) => !current.has(d)).length);

  /** What's next for the mode shown: DXCC at 100, Honor Roll within 9 of every current entity, then all. */
  let next = $derived.by(() => {
    const have = modeCounts.get(mode)!.confirmed;
    const honor = Math.max(100, total - 9);
    if (have < 100) return { label: "DXCC", at: 100, have };
    if (have < honor) return { label: "Honor Roll", at: honor, have };
    if (have < total) return { label: "#1 Honor Roll", at: total, have };
    return null;
  });

  const cellOf = (e: DxccEntity, b: string): Cell => {
    const m = tally.get(key) ?? { any: new Map<number, Cell>(), bands: new Map<string, Cell>() };
    return b ? (m.bands.get(`${e.dxcc}|${b}`) ?? 0) : (m.any.get(e.dxcc) ?? 0);
  };

  let rows = $derived.by(() => {
    const q = search.trim().toUpperCase();
    return entities.filter((e) => {
      if (q && !e.prefix.toUpperCase().startsWith(q) && !e.name.toUpperCase().includes(q)) return false;
      const c = cellOf(e, band);
      return show === "all" || (show === "unconfirmed" ? c < 2 : show === "worked" ? c === 1 : c === 0);
    });
  });

  /** For the countries worked but not confirmed: the stations worked there, in the mode and band shown, newest first. */
  let workedWith = $derived.by(() => {
    const out = new Map<number, QsoRow[]>();
    if (show !== "worked") return out;
    for (const r of qsos) {
      if (r.dxcc == null || r.qtc || confirmedForDxcc(r)) continue;
      if (band && r.band !== band) continue;
      if (key.startsWith("m:") ? r.mode.toUpperCase() !== key.slice(2) : key !== "all" && modeClass(r.mode) !== key) continue;
      let list = out.get(r.dxcc);
      if (!list) out.set(r.dxcc, (list = []));
      list.push(r);
    }
    for (const list of out.values()) list.sort((a, b) => (a.time < b.time ? 1 : -1));
    return out;
  });

  /** Countries confirmed on any band, for the mode shown: the Any column's count. */
  let anyConfirmed = $derived(entities.filter((e) => cellOf(e, "") === 2).length);

  const CELL_TEXT = ["", "W", "✓"];
  const CELL_TITLE = ["not worked", "worked, not confirmed", "confirmed"];
  const short = (b: string) => b.replace(/m$/, "");
</script>

<Modal title="DXCC award" {onclose} wide>
  {#if loadError}
    <p class="bad">Couldn't read the country list: {loadError}</p>
  {:else if !total}
    <p class="muted">Reading the country list…</p>
  {:else}
    <div class="modes" role="tablist">
      {#each MODES as m (m.key)}
        {@const c = modeCounts.get(m.key)!}
        <button role="tab" aria-selected={mode === m.key} class:on={mode === m.key} onclick={() => {
            mode = m.key;
            specific = "";
          }}>
          <span class="mname">{m.name}</span>
          <span class="mnum"><b>{c.confirmed}</b> / {c.worked}</span>
        </button>
      {/each}
    </div>
    <p class="muted small">Confirmed / worked, of {total} current entities.</p>

    {#if next}
      <div class="next">
        <div class="bar"><div style:width="{Math.min(100, (next.have / next.at) * 100)}%"></div></div>
        <span>
          <b>{next.at - next.have}</b> more confirmed for {next.label} ({next.have} of {next.at})
        </span>
      </div>
    {:else}
      <p class="ok">Every current entity confirmed: #1 Honor Roll.</p>
    {/if}

    <div class="extras">
      <div>
        <h4>DXCC Challenge</h4>
        <p><b>{challenge.toLocaleString()}</b> band-countries confirmed, 160–6 m <span class="muted">(award from 1,000)</span></p>
      </div>
      <div>
        <h4>5-Band DXCC</h4>
        <p class="five">
          {#each FIVE_BAND as b (b)}
            {@const n = mixedBands.get(b)!.confirmed}
            <span class:done={n >= 100} title="{n} confirmed on {b}">{short(b)}: {n}{n >= 100 ? " ✓" : ""}</span>
          {/each}
        </p>
      </div>
    </div>

    <div class="views" role="tablist">
      <button role="tab" aria-selected={show2 === "grid"} class:on={show2 === "grid"} onclick={() => (show2 = "grid")}>Countries</button>
      <button role="tab" aria-selected={show2 === "time"} class:on={show2 === "time"} onclick={() => (show2 = "time")}>Over time</button>
      <label class="check" title="ARRL only accepts LoTW and QSL cards for DXCC">
        <input type="checkbox" bind:checked={countQrz} /> Count QRZ.com confirmations
      </label>
    </div>

    {#if show2 === "time"}
      <DxccTimeline
        {qsos}
        {current}
        counts={(r) => (mode === "all" || modeClass(r.mode) === mode) && (!specific || r.mode.toUpperCase() === specific)}
        confirmedOf={confirmedForDxcc}
        label={specific || MODES.find((m) => m.key === mode)!.name}
      />
    {:else}
    <div class="filters">
      <input type="search" placeholder="Prefix or country" bind:value={search} spellcheck="false" />
      <select bind:value={show} aria-label="Which countries">
        <option value="all">All countries</option>
        <option value="unconfirmed">Not confirmed</option>
        <option value="worked">Worked, not confirmed</option>
        <option value="unworked">Not worked</option>
      </select>
      <select bind:value={specific} aria-label="Which mode">
        <option value="">Any mode</option>
        {#each modeChoices as m (m)}<option value={m}>{m}</option>{/each}
      </select>
      <select bind:value={band} aria-label="On which band">
        <option value="">Any band</option>
        {#each BANDS as b (b)}<option value={b}>On {b}</option>{/each}
      </select>
      <span class="muted small">{rows.length} shown</span>
    </div>

    <div class="grid">
      <table>
        <thead>
          <tr>
            <th class="pfx">Prefix</th>
            <th>Country</th>
            {#if show === "worked"}<th class="with">Worked with</th>{/if}
            <th class="band any" title="Any band: {anyConfirmed} confirmed">
              <span>Any</span>
              <small>{anyConfirmed}</small>
            </th>
            {#each BANDS as b (b)}
              {@const c = bandCounts.get(b)!}
              <th class="band" class:sel={band === b} title="{b}: {c.confirmed} confirmed, {c.worked} worked">
                <button onclick={() => (band = band === b ? "" : b)}>{short(b)}</button>
                <small>{c.confirmed}</small>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each rows as e (e.dxcc)}
            {@const all = cellOf(e, "")}
            <tr>
              <td class="pfx mono">{e.prefix}</td>
              <td class="name" title="DXCC {e.dxcc} · {e.cont}">{e.name}</td>
              {#if show === "worked"}
                {@const list = workedWith.get(e.dxcc) ?? []}
                <td class="with" title={list.map((q) => `${q.call} ${q.band} ${q.mode} ${q.time.slice(0, 10)}`).join("\n")}>
                  {#each list.slice(0, 4) as q, i (q.id)}
                    {@const asked = q.qsl_rcvd?.toUpperCase() === "R"}
                    {i ? " · " : ""}<button
                      class="call mono"
                      onclick={() => openUrl(`https://www.qrz.com/db/${encodeURIComponent(q.call)}`)}
                      title="{q.call} on QRZ.com: QSL route, manager and OQRS">{q.call}</button
                    >
                    <span class="muted">{q.band} {q.mode}</span>
                    {#if onrequest}<button
                        class="ask"
                        class:asked
                        onclick={() => onrequest(q, !asked)}
                        title={asked ? "QSL card asked for: click if not" : "Mark the QSL card as asked for (by card, OQRS or the bureau): it's kept as ADIF's QSL_RCVD R"}
                        aria-pressed={asked}>✉{asked ? " asked" : ""}</button
                      >{/if}
                  {/each}{#if list.length > 4}<span class="muted"> and {list.length - 4} more</span>{/if}
                </td>
              {/if}
              <td class="cell any c{all}" title="{e.name} on any band: {CELL_TITLE[all]}">{CELL_TEXT[all]}</td>
              {#each BANDS as b (b)}
                {@const c = cellOf(e, b)}
                <td class="cell c{c}" class:sel={band === b} title="{e.name} on {b}: {CELL_TITLE[c]}">{CELL_TEXT[c]}</td>
              {/each}
            </tr>
          {:else}
            <tr><td colspan={BANDS.length + (show === "worked" ? 4 : 3)} class="muted">No countries match.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    {/if}

    <p class="muted small note">
      From the contacts in this log. Confirmed means by LoTW or QSL card, which is what ARRL accepts for DXCC{countQrz
        ? ", and here QRZ.com's own confirmations too"
        : ""}. W is worked, not yet confirmed.{#if deleted}
        {" "}{deleted} {deleted === 1 ? "country" : "countries"} worked that aren't current entities aren't counted.{/if}
    </p>
  {/if}
</Modal>

<style>
  .with .call {
    all: unset;
    cursor: pointer;
    text-decoration: underline dotted;
  }
  .with .ask {
    font-size: 0.7rem;
    padding: 0 5px;
    margin-left: 2px;
    opacity: 0.7;
  }
  .with .ask.asked {
    opacity: 1;
    color: var(--ok);
    border-color: var(--ok);
  }
  th.with,
  td.with {
    text-align: left;
    min-width: 14rem;
    max-width: 24rem;
    font-size: 0.8rem;
    white-space: normal;
  }
  .modes {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px;
  }
  .modes button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 6px 10px;
  }
  .modes button.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--panel));
  }
  .mname {
    font-size: 0.75rem;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .mnum {
    font-size: 1.05rem;
  }
  .mnum b {
    color: var(--ok);
    font-size: 1.3rem;
  }
  .small {
    font-size: 0.78rem;
  }
  .next {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 0 4px;
    font-size: 0.85rem;
  }
  .bar {
    flex: 0 0 180px;
    height: 8px;
    border-radius: 4px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--ok);
  }
  .extras {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    margin: 10px 0;
  }
  .extras h4 {
    margin: 0 0 2px;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .extras p {
    margin: 0;
    font-size: 0.85rem;
  }
  .five {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .five span {
    color: var(--muted);
  }
  .five span.done {
    color: var(--ok);
    font-weight: 700;
  }
  .views {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
  }
  .views button {
    font-size: 0.8rem;
    padding: 3px 12px;
  }
  .views button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .views .check {
    margin-left: auto;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
  }
  .filters input[type="search"] {
    width: 11rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 0.8rem;
  }
  .grid {
    max-height: 46vh;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8rem;
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--panel-2);
    z-index: 1;
    text-align: left;
    padding: 4px 6px;
    font-weight: 600;
    color: var(--label);
  }
  th.band {
    text-align: center;
    padding: 2px;
  }
  th.band button {
    display: block;
    width: 100%;
    padding: 1px 4px;
    font-size: 0.75rem;
    border: none;
    background: none;
  }
  th.band.any span {
    display: block;
    padding: 1px 4px;
    font-size: 0.75rem;
  }
  /* Set apart from the bands it sums up. */
  th.any,
  td.any {
    border-right: 1px solid var(--border);
  }
  th.band small {
    display: block;
    color: var(--ok);
    font-weight: 400;
  }
  th.sel,
  td.sel {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  th.band.sel button {
    color: var(--accent);
    font-weight: 700;
  }
  td {
    padding: 2px 6px;
    border-top: 1px solid var(--border);
  }
  .pfx {
    width: 4.5rem;
  }
  .name {
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cell {
    width: 2.4rem;
    text-align: center;
    font-weight: 700;
  }
  .cell.c1 {
    color: var(--warn);
  }
  .cell.c2 {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 14%, transparent);
  }
  .note {
    margin: 8px 0 0;
  }
  .bad {
    color: var(--bad);
  }
  .ok {
    color: var(--ok);
  }
</style>
