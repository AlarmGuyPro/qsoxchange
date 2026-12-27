<script lang="ts">
  import PopOutButton from "./PopOutButton.svelte";
  import SpotMenu from "./SpotMenu.svelte";
  import { postSpot } from "$lib/chatpost";
  import { isMyCall } from "$lib/contestinfo";
  import { api, errorText, hhmm, type ClusterStatus, type QsoRow, type RbnHeard, type Spot } from "$lib/api";
  import { needIndex } from "$lib/needed.svelte";
  import { chirp, chirpSetting, setChirp } from "$lib/chirp.svelte";
  import { loadVerdictData, stationVerdict } from "$lib/verdict.svelte";
  import { verdictText } from "$lib/verdict";
  import { spotMode } from "$lib/bandplan";

  let {
    spots,
    status,
    qsos,
    onspot,
    onlookup,
    onsettings,
    onlogin,
    onspotbox,
    myCall = "",
    alertSpotted = true,
    onpopout,
    onmove,
    middle = false,
    fill = false,
    chatOn = false,
    assistNote = "",
    general = true,
    locator = "",
  }: {
    /** Recent spots, oldest first. */
    spots: Spot[];
    status: ClusterStatus;
    /** The whole log, to tell which countries are still needed. */
    qsos: QsoRow[];
    onspot: (spot: Spot) => void;
    /** Look a station up: its details and where it is from you. */
    onlookup?: (spot: Spot) => void;
    /** Open the DX cluster settings: the login, and the band and mode filters. */
    onsettings?: () => void;
    /** Log in as another name: the one a clash suggests. */
    onlogin?: (login: string) => void;
    /** Open the box to spot a station by typing its call, frequency and comment; none in a window of its own. */
    onspotbox?: () => void;
    /** Your own callsign: when it's spotted, its row is marked here. */
    myCall?: string;
    alertSpotted?: boolean;
    /** Pop this panel out into its own window; none when it already is. */
    onpopout?: () => void;
    /** Move it between the side panels and the middle, beside the log; none in a window of its own. */
    onmove?: () => void;
    /** It's in the middle: it fills the room it's given, as the log does. */
    middle?: boolean;
    /** It fills the height it's given (a panel under the log, made a set height). */
    fill?: boolean;
    /** The chat is on: spots can be posted in it. */
    chatOn?: boolean;
    /** In a non-assisted contest entry: a reminder that using spots makes it assisted. */
    assistNote?: string;
    /** An everyday log: the chase list and the awards count toward what a spot is worth. */
    general?: boolean;
    /** Your grid square, for the beam heading to each spot. */
    locator?: string;
  } = $props();

  loadVerdictData();

  /** What a spot is worth: every reason, most wanted first, and the beam heading. */
  const verdictFor = (s: Spot) =>
    stationVerdict({ call: s.call, dxcc: s.dxcc, band: s.band, mode: modeOf(s) || null, cont: s.cont, cqz: s.cqz, country: s.country }, qsos, {
      general,
      myCall,
      locator,
    });

  const MAX_SHOWN = 100;
  const FILTER_KEY = "qsoxchange.cluster.filter";
  const MINUTES_KEY = "qsoxchange.cluster.minutes";
  const DETAILS_KEY = "qsoxchange.cluster.details";

  /** The tile's width: wide enough (popped out, or the column dragged wider), each spot's mode, time and spotter get
   * columns of their own. */
  let width = $state(0);
  const WIDE = 520;
  let wide = $derived(width >= WIDE);
  /** Wider still (the pop-out as it opens): the comment gets a column too. */
  const WIDER = 760;
  let wider = $derived(width >= WIDER);
  /** Details: a second line under each spot, with its mode, time, spotter and comment (in a wide tile, the comment). */
  let details = $state(
    (() => {
      try {
        return localStorage.getItem(DETAILS_KEY) === "1";
      } catch {
        return false;
      }
    })(),
  );
  $effect(() => {
    try {
      localStorage.setItem(DETAILS_KEY, details ? "1" : "0");
    } catch {
      // Not stored: the choice lasts until the app closes.
    }
  });
  const modeOf = (s: Spot) => (s.band ? spotMode(s.band, s.freq_khz, s.comment) : null) ?? "";
  /** A spot's second line: what the columns don't already show. */
  function detailLine(s: Spot): string {
    if (wider) return "";
    return (wide ? [s.comment] : [modeOf(s), hhmm(s.time), s.spotter, s.comment]).filter(Boolean).join(" · ");
  }
  /** Time frames offered, in minutes; the app keeps two hours of spots. */
  const FRAMES = [10, 15, 30, 60, 120];

  function savedMinutes(): number {
    try {
      const m = Number(localStorage.getItem(MINUTES_KEY));
      return FRAMES.includes(m) ? m : 30;
    } catch {
      return 30;
    }
  }
  let minutes = $state(savedMinutes());
  $effect(() => {
    try {
      localStorage.setItem(MINUTES_KEY, String(minutes));
    } catch {
      // Not stored: the choice lasts until the app closes.
    }
  });
  let frameText = $derived(minutes < 60 ? `${minutes} minutes` : minutes === 60 ? "hour" : `${minutes / 60} hours`);

  type Filter = "country" | "band" | "dxped" | "all";
  function savedFilter(): Filter {
    try {
      const f = localStorage.getItem(FILTER_KEY);
      return f === "band" || f === "dxped" || f === "all" ? f : "country";
    } catch {
      return "country";
    }
  }
  let filter = $state<Filter>(savedFilter());
  $effect(() => {
    try {
      localStorage.setItem(FILTER_KEY, filter);
    } catch {
      // Not stored: the choice lasts until the app closes.
    }
  });

  // Ages spots off the list without waiting for a new one.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  let worked = $derived(needIndex(qsos).dxcc);
  let workedBand = $derived(needIndex(qsos).dxccBand);

  let search = $state("");
  let query = $derived(search.trim().toUpperCase());

  /** Whether a spot is a new country, a country new on its band, or neither. */
  function need(s: Spot): "country" | "band" | null {
    if (s.dxcc == null) return null;
    if (!worked.has(s.dxcc)) return "country";
    return s.band && !workedBand.has(`${s.dxcc}|${s.band}`) ? "band" : null;
  }

  /** Whether the list, with its filter, shows a spot (searching aside). */
  function wantedSpot(s: Spot, n: "country" | "band" | null): boolean {
    // DXpedition spots always show, worked or not; All shows every spot, the needed ones marked.
    return filter === "all" || !!s.dxpedition || (filter !== "dxped" && (n === "country" || (filter === "band" && n === "band")));
  }

  // A chirp when a spot the list shows comes in: not for the node's backlog on connecting, nor a station already
  // in the list on that band.
  let heardUpTo: Spot | undefined;
  $effect(() => {
    const latest = spots[spots.length - 1];
    if (!latest || latest === heardUpTo) return;
    const first = heardUpTo === undefined;
    heardUpTo = latest;
    if (first || !chirpSetting.on || Date.now() - new Date(latest.time).getTime() > 10 * 60_000) return;
    if (!wantedSpot(latest, need(latest))) return;
    const again = spots.some(
      (o) => o !== latest && o.call === latest.call && o.band === latest.band && Date.now() - new Date(o.time).getTime() < minutes * 60_000,
    );
    if (!again) chirp("spot");
  });

  function matches(s: Spot): boolean {
    return [s.call, s.country ?? "", s.band ?? "", s.comment, s.dxpedition?.entity ?? ""].some((x) => x.toUpperCase().includes(query));
  }

  /**
   * Newest first, one per call and band: the needed spots, or while searching,
   * every spot that matches, needed or not.
   */
  let shown = $derived.by(() => {
    const out: (Spot & { need: "country" | "band" | null })[] = [];
    const seen = new Set<string>();
    for (let i = spots.length - 1; i >= 0 && out.length < MAX_SHOWN; i--) {
      const s = spots[i];
      if (now - new Date(s.time).getTime() > minutes * 60_000) continue;
      const n = need(s);
      const wanted = wantedSpot(s, n);
      if (query ? !matches(s) : !wanted) continue;
      const key = `${s.call}|${s.band}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ ...s, need: n });
    }
    return out;
  });

  // ── Who's hearing each spot: the RBN's skimmers, asked for the spots in the list every half minute ──
  let rbn = $state<{ on: boolean; heard: Map<string, RbnHeard> }>({ on: false, heard: new Map() });
  let rbnKeys = $derived(shown.map((s) => `${s.call}|${s.band ?? ""}`).join(","));
  $effect(() => {
    const keys = rbnKeys ? rbnKeys.split(",") : [];
    const ask = () => {
      if (!keys.length) return;
      const pairs = keys.map((k) => k.split("|")).map(([c, b]) => [c, b || null] as [string, string | null]);
      api
        .rbnHeard(pairs)
        .then((a) => (rbn = { on: a.on, heard: new Map(keys.flatMap((k, i) => (a.heard[i] ? [[k, a.heard[i]!] as const] : []))) }))
        .catch(() => {});
    };
    const first = setTimeout(ask, 400);
    const timer = setInterval(ask, 30_000);
    return () => {
      clearTimeout(first);
      clearInterval(timer);
    };
  });
  /** What the skimmers say of a spot, for its tooltip: "" where they wouldn't hear it (phone, data) or RBN is off. */
  function rbnText(s: Spot): string {
    if (!rbn.on) return "";
    const h = rbn.heard.get(`${s.call}|${s.band ?? ""}`);
    if (!h) return /^(CW|RTTY)$/.test(modeOf(s)) ? "RBN: not heard by a skimmer in the last 10 minutes" : "";
    const best = h.best_snr != null ? `, best ${h.best_snr} dB by ${h.best_by}${h.best_cont ? ` (${h.best_cont})` : ""}` : "";
    const near = h.near ? `, ${h.near} on your continent` : ", none on your continent";
    return `RBN: heard by ${h.skimmers} skimmer${h.skimmers === 1 ? "" : "s"} in the last 10 minutes${best}${near}${h.wpm ? ` · ${h.wpm} WPM` : ""}`;
  }

  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && search) {
      e.preventDefault();
      e.stopPropagation();
      search = "";
    }
  }

  /** Your own callsign's latest spot on each band in the time frame, newest first, marked
   * in the list however needed it is. A fresh one (the last 5 minutes) flashes. */
  let mine = $derived.by(() => {
    if (!alertSpotted || !myCall) return [];
    const latest = new Map<string, Spot>();
    for (const s of spots) {
      if (!isMyCall(s.call, myCall) || now - new Date(s.time).getTime() > minutes * 60_000) continue;
      const k = s.band ?? "";
      if (!latest.has(k) || s.time > latest.get(k)!.time) latest.set(k, s);
    }
    return [...latest.values()].sort((a, b) => (a.time < b.time ? 1 : -1)).slice(0, 3);
  });
  const FRESH_MS = 5 * 60_000;

  /** The right-click menu: which station, and where. */
  let menu = $state<{ spot: Spot; x: number; y: number } | null>(null);

  let unknownCountries = $derived(spots.length > 0 && spots.every((s) => s.dxcc == null));
  let refreshNote = $state("");
</script>

<section bind:clientWidth={width} class:middle={middle || fill}>
  <div class="head">
    <h3>DX cluster</h3>
    <span class="dot" class:on={status.connected} title={status.error ?? status.node}></span>
    {#if shown.length}
      <span class="count" title={query ? "Spots matching the search" : "Needed spots in this time frame"}
        >{shown.length}{shown.length === MAX_SHOWN ? "+" : ""}</span
      >
    {/if}
    <button
      class="cog"
      class:lit={chirpSetting.on}
      aria-pressed={chirpSetting.on}
      onclick={() => {
        setChirp(!chirpSetting.on);
        if (chirpSetting.on) chirp("spot", true);
      }}
      title={chirpSetting.on
        ? "Chirping for new spots the list shows (and a brighter one for needed or chased stations). Click to stop"
        : "Chirp when a new spot comes into the list, as its filter shows them (New, Band, DXped or All). Click to start"}
      aria-label={chirpSetting.on ? "Stop the chirp for new spots" : "Chirp for new spots"}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <path fill="currentColor" d="M8 1.5a1 1 0 0 1 1 1v.6a4.5 4.5 0 0 1 3.5 4.4v2.8l1.3 1.6a.6.6 0 0 1-.5 1H2.7a.6.6 0 0 1-.5-1l1.3-1.6V7.5A4.5 4.5 0 0 1 7 3.1v-.6a1 1 0 0 1 1-1zM6.3 13.9h3.4a1.7 1.7 0 0 1-3.4 0z" />
        {#if !chirpSetting.on}<path d="M2 2l12 12" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />{/if}
      </svg>
    </button>
    {#if onspotbox}
      <button class="cog spotbox" onclick={onspotbox} title="Spot a station: type its call, frequency and a comment" aria-label="Spot a station">Spot…</button>
    {/if}
    <button
      class="cog"
      onclick={() => api.clusterRefresh().catch((e) => (refreshNote = errorText(e)))}
      disabled={!status.connected}
      title={refreshNote || "Ask the cluster for its recent spots again (sh/dx), if the list or spectrum looks stale"}
      aria-label="Refresh spots from the cluster">↻</button
    >
    {#if onsettings}
      <button class="cog" onclick={onsettings} title="DX cluster settings: login, and which bands and modes to show" aria-label="DX cluster settings">
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
          <path
            fill="currentColor"
            d="M9.4 1h-2.8l-.4 1.9a5.6 5.6 0 0 0-1.3.8L3 3.1 1.6 5.5l1.5 1.3a5.6 5.6 0 0 0 0 1.5L1.6 9.6 3 12l1.9-.6c.4.3.8.6 1.3.8l.4 1.9h2.8l.4-1.9c.5-.2.9-.5 1.3-.8l1.9.6 1.4-2.4-1.5-1.3a5.6 5.6 0 0 0 0-1.5l1.5-1.3L13 3.1l-1.9.6a5.6 5.6 0 0 0-1.3-.8L9.4 1zM8 10.4a2.4 2.4 0 1 1 0-4.8 2.4 2.4 0 0 1 0 4.8z"
          />
        </svg>
      </button>
    {/if}
    {#if onmove}
      <button
        class="move"
        onclick={onmove}
        title={middle ? "Move the DX cluster back to the side panels" : "Move the DX cluster to the middle, beside the log, the same size as it"}
        aria-label={middle ? "Move the DX cluster to the side" : "Move the DX cluster to the middle"}>{middle ? "⇥" : "⇤"}</button
      >
    {/if}
    {#if onpopout}<PopOutButton onclick={onpopout} />{/if}
  </div>
  {#if assistNote}<p class="assist" title="Check the contest's rules: assisted and non-assisted entries are scored apart">{assistNote}</p>{/if}
  {#if mine.length}
    <ul class="mine" aria-label="Your callsign has been spotted" aria-live="polite">
      {#each mine as s (`${s.call}|${s.band}`)}
        <li>
          <button
            class:fresh={now - new Date(s.time).getTime() < FRESH_MS}
            onclick={() => onspot(s)}
            title="You were spotted by {s.spotter} at {hhmm(s.time)}{s.comment ? ` · ${s.comment}` : ''}. Click to go to that frequency."
          >
            <span class="you">SPOTTED</span>
            <span class="mono freq">{s.freq_khz.toFixed(1)}</span>
            <span class="mono call">{s.call}</span>
            <span class="by">by {s.spotter} · {hhmm(s.time)}{s.comment ? ` · ${s.comment}` : ""}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="options">
    <select bind:value={filter} aria-label="Which spots to show">
      <option value="country">New countries</option>
      <option value="band">New countries and bands</option>
      <option value="dxped">DXpeditions only</option>
      <option value="all">All spots</option>
    </select>
    <select bind:value={minutes} aria-label="How far back to show spots">
      {#each FRAMES as m (m)}
        <option value={m}>{m < 60 ? `Last ${m} min` : m === 60 ? "Last hour" : `Last ${m / 60} hours`}</option>
      {/each}
    </select>
    <button
      class="details"
      class:on={details}
      onclick={() => (details = !details)}
      aria-pressed={details}
      disabled={wider}
      title={wider
        ? "Everything is in the columns at this width"
        : wide
        ? "A second line under each spot with its comment"
        : "A second line under each spot: its mode, time (UTC), who spotted it, and the comment. Widen the tile or pop it out for them as columns."}
      >Details</button
    >
  </div>
  <input
    type="search"
    class="search"
    bind:value={search}
    onkeydown={onSearchKeydown}
    placeholder="Search spots: call, country, band…"
    aria-label="Search all spots in this time frame"
    title="Searches every spot in the time frame, worked or not. Esc clears."
    spellcheck="false"
    autocomplete="off"
  />

  {#if !status.node}
    <p class="muted">Off. Turn it on under Settings.</p>
  {:else if status.error}
    <p class="bad">{status.error}</p>
    {#if status.clash && onlogin}
      <p><button class="small" onclick={() => onlogin(status.clash!)}>Log in as {status.clash} here</button></p>
    {/if}
  {:else if !status.connected}
    <p class="muted">Connecting to {status.node}…</p>
  {:else if unknownCountries && !query}
    <p class="muted">Countries unknown: download the country file under Settings.</p>
  {:else if query && !shown.length}
    <p class="muted">No spots match “{search.trim()}” in the last {frameText}.</p>
  {:else if !shown.length}
    <p class="muted">
      No spots of {filter === "dxped" ? "DXpeditions" : filter === "band" ? "new countries or bands" : "new countries"} in
      the last {frameText}.
    </p>
  {/if}

  {#if shown.length}
    <ul class:wide class:wider>
      {#if wide}
        <!-- The columns' names, lined up with the rows below. -->
        <li class="colhead" aria-hidden="true">
          <span class="freq">kHz</span>
          <span>Call</span>
          <span>Country</span>
          <span>Mode</span>
          <span>UTC</span>
          <span>Spotter</span>
          {#if wider}<span>Comment</span>{/if}
          <span class="bandhead">Band</span>
        </li>
      {/if}
      {#each shown as s (`${s.call}|${s.band}`)}
        {@const v = verdictFor(s)}
        {@const top = v.reasons[0]}
        {@const why = [verdictText(v), rbnText(s)].filter(Boolean).join("\n")}
        {@const skim = rbn.on ? rbn.heard.get(`${s.call}|${s.band ?? ""}`) : undefined}
        <li>
          <button
            class:dxped={!!s.dxpedition}
            onclick={() => onspot(s)}
            oncontextmenu={(e) => {
              if (!onlookup) return;
              e.preventDefault();
              menu = { spot: s, x: e.clientX, y: e.clientY };
            }}
            title="{s.dxpedition
              ? `DXpedition to ${s.dxpedition.entity} until ${s.dxpedition.end}${s.dxpedition.qsl ? ` · QSL ${s.dxpedition.qsl}` : ''} · `
              : ''}{s.comment ? `${s.comment} · ` : ''}spotted by {s.spotter} at {hhmm(s.time)}. Click to log, right-click for more.{why
              ? `\n${why}`
              : ''}"
          >
            <span class="mono freq">{s.freq_khz.toFixed(1)}</span>
            <span class="mono call">{s.call}{#if skim}<sup class="rbn" class:near={skim.near > 0}>{skim.skimmers}</sup>{/if}</span>
            <span class="country" title={s.country}
              >{#if s.dxpedition}<span class="dxp" title="DXpedition">DXP</span>{/if}{s.country}</span
            >
            {#if wide}
              <span class="mono col mode">{modeOf(s)}</span>
              <span class="mono col">{hhmm(s.time)}</span>
              <span class="mono col spotter" title="Spotted by {s.spotter}">{s.spotter}</span>
              {#if wider}<span class="col comment" title={s.comment}>{s.comment}</span>{/if}
            {/if}
            {#if top}
              <span
                class="tag"
                class:chase={top.kind === "chase"}
                class:band={top.kind === "band" || top.kind === "mode"}
                class:minor={top.kind === "award" || top.kind === "confirm" || top.kind === "lotw"}>{top.short}</span
              >
            {:else}
              <span class="worked" title="Worked on {s.band}">{s.band ?? ""}</span>
            {/if}
            {#if details && detailLine(s)}
              <span class="detail">{detailLine(s)}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if menu && onlookup}
  <SpotMenu
    spot={menu.spot}
    x={menu.x}
    y={menu.y}
    {onlookup}
    onwork={onspot}
    onchat={chatOn ? postSpot : undefined}
    onclose={() => (menu = null)}
  />
{/if}

<style>
  /* A non-assisted contest entry: a quiet reminder. */
  .assist {
    margin: 0;
    font-size: 0.75rem;
    color: var(--warn);
  }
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
  /* In the middle: the whole height it's given, the list taking what the rest leaves. */
  section.middle {
    height: 100%;
    box-sizing: border-box;
  }
  section.middle ul {
    flex: 1;
    max-height: none;
  }
  .move {
    padding: 0 6px;
    line-height: 1.3;
    font-size: 0.85rem;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.on {
    background: var(--ok);
  }
  .cog {
    all: unset;
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 3px;
    color: var(--muted);
    cursor: pointer;
  }
  .cog:hover,
  .cog:focus-visible {
    color: var(--accent);
    background: var(--hover);
  }
  .cog.lit {
    color: var(--accent);
  }
  /* A word, not an icon: wider than the others. */
  .cog.spotbox {
    width: auto;
    padding: 0 6px;
    font-size: 0.75rem;
    border: 1px solid var(--border);
  }
  /* Your own callsign, spotted: red, and flashing while it's fresh. */
  .mine {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .mine button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: grid;
    grid-template-columns: auto auto auto 1fr;
    gap: 6px;
    align-items: center;
    padding: 3px 6px;
    border: 1px solid #fff;
    border-radius: 4px;
    background: linear-gradient(180deg, #d63a1f, #a81c0a);
    color: #fff;
    font-size: 0.82rem;
    cursor: pointer;
  }
  .mine button.fresh {
    animation: spotted 0.9s ease-in-out infinite;
  }
  @keyframes spotted {
    50% {
      border-color: #ffd600;
      box-shadow: 0 0 0 3px rgb(255 214 0 / 0.65);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .mine button.fresh {
      animation: none;
      border-color: #ffd600;
    }
  }
  .mine .you {
    padding: 0 5px;
    border-radius: 3px;
    background: #fff;
    color: #a81c0a;
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.05em;
  }
  .mine .call {
    font-weight: 800;
  }
  .mine .by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    margin-left: auto;
    font-size: 0.75rem;
    color: var(--muted);
  }
  .options {
    display: flex;
    gap: 6px;
  }
  select {
    flex: 1;
    min-width: 0;
    font-size: 0.75rem;
    padding: 1px 4px;
  }
  p {
    margin: 2px 0;
    font-size: 0.85rem;
  }
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--bad);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: auto;
    max-height: 20em;
  }
  li button {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: grid;
    /* Room for a VHF spot's frequency (144174.0): at 4.2em it ran into the call. */
    grid-template-columns: 4.9em 6.6em 1fr auto;
    gap: 6px;
    align-items: center;
    padding: 2px 4px;
    border-radius: 3px;
    font-size: 0.85rem;
    cursor: pointer;
  }
  li button:hover,
  li button:focus-visible {
    background: var(--hover);
  }
  .freq {
    text-align: right;
    color: var(--muted);
  }
  .call {
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* One line per spot: a long name is cut short, and shown whole on hover. */
  /* Wide: mode, time and spotter as columns, and wider still the comment. Every column but the country (and the
     comment) has a fixed width, so the columns line up from row to row whatever the tag at the end says. */
  /* In rem, not em: the heading row's text is smaller than the spots', and em widths would shrink its columns. */
  ul.wide li button,
  ul.wide .colhead {
    grid-template-columns: 3.75rem 5.6rem minmax(4.25rem, 1fr) 3.75rem 2.4rem 5.8rem 3.25rem;
  }
  ul.wider li button,
  ul.wider .colhead {
    grid-template-columns: 3.75rem 5.6rem minmax(4.25rem, 1fr) 3.75rem 2.4rem 5.8rem minmax(5.1rem, 1.4fr) 3.25rem;
  }
  .colhead {
    display: grid;
    gap: 6px;
    padding: 0 4px 3px;
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
    margin-bottom: 2px;
    position: sticky;
    top: 0;
    background: var(--panel);
  }
  .colhead .freq,
  .colhead .bandhead {
    text-align: right;
  }
  .comment {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  ul.wide .tag,
  ul.wide .worked {
    justify-self: end;
  }
  .col {
    color: var(--muted);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .spotter {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Details: the second line, across the row. */
  .detail {
    grid-column: 1 / -1;
    padding-left: calc(4.2em + 6px);
    color: var(--muted);
    font-size: 0.72rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-top: -2px;
  }
  .details {
    flex: none;
    font-size: 0.72rem;
    padding: 1px 6px;
    border-radius: 8px;
    color: var(--muted);
  }
  .details.on {
    color: var(--fg);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 22%, var(--panel));
  }
  .country {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    padding: 0 5px;
    border: 1px solid var(--accent);
    border-radius: 8px;
    color: var(--accent);
    font-size: 0.7rem;
    font-weight: 700;
  }
  .tag.band {
    border-color: var(--warn);
    color: var(--warn);
  }
  /* How many RBN skimmers hear it now; brighter when one is on your continent. */
  .rbn {
    margin-left: 2px;
    font-size: 0.65rem;
    color: var(--muted);
  }
  .rbn.near {
    color: var(--ok);
    font-weight: 700;
  }
  /* On the chase list: filled, the strongest of the tags. */
  .tag.chase {
    background: var(--accent);
    color: var(--panel);
  }
  /* Worth a look, not a new one: an award's new unit, or a confirmation still to get. */
  .tag.minor {
    border-color: var(--border);
    color: var(--muted);
    font-weight: 600;
  }
  li button.dxped .call {
    color: var(--accent);
  }
  .dxp {
    margin-right: 4px;
    padding: 0 4px;
    border-radius: 3px;
    background: var(--accent);
    color: var(--panel);
    font-size: 0.65rem;
    font-weight: 700;
  }
  .worked {
    padding: 0 6px;
    font-size: 0.7rem;
    color: var(--muted);
  }
  .search {
    font-size: 0.8rem;
    padding: 3px 6px;
  }
</style>
