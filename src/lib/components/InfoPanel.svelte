<script lang="ts">
  import PopOutButton from "./PopOutButton.svelte";
  import ContestRateDialog from "./ContestRateDialog.svelte";
  import ContestReportDialog from "./ContestReportDialog.svelte";
  import ScoreReplayDialog from "./ScoreReplayDialog.svelte";
  import type { LogView, Place, Spot } from "$lib/api";
  import {
    clockZ,
    fatigue,
    gray,
    hm,
    locatorToLatLon,
    onOff,
    rates,
    type Gray,
  } from "$lib/contestinfo";

  let {
    view,
    place = null,
    ownSpots = [],
    onpopout,
  }: {
    view: LogView;
    /** Where the call being entered is, for its gray line. */
    place?: Place | null;
    /** Spots of your own call, oldest first. */
    ownSpots?: Spot[];
    /** Pop this panel out into its own window; none when it already is. */
    onpopout?: () => void;
  } = $props();

  // Ticks over, so "3 min ago" and the gray line stay current without a new contact.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(timer);
  });

  /** The rate through the whole contest, in its own window. */
  let rateOpen = $state(false);
  let reportOpen = $state(false);
  let replayOpen = $state(false);

  /** The contest's period. */
  let start = $derived(new Date(view.setup.start).getTime());
  let end = $derived(start + view.contest.duration_minutes * 60_000);
  let timed = $derived(view.contest.duration_minutes > 0);

  /** Contact times, not counting dupes or invalid ones. */
  let times = $derived(
    view.qsos
      .filter((q) => !q.dupe && !q.invalid)
      .map((q) => new Date(q.time).getTime())
      .sort((a, b) => a - b),
  );
  let r = $derived(rates(times, now));
  /** A gap this long between contacts is off time: 30 minutes, or longer where the rules say so. */
  let offMin = $derived(view.contest.min_off_minutes ?? 30);
  let breaks = $derived(onOff(times, timed ? Math.min(now, end) : now, offMin));
  /** Single operators' limit on time on the air, if the contest has one, and how close to it: past 90% amber, over red. */
  let limitMs = $derived((view.contest.max_on_minutes ?? 0) * 60_000);
  let limitState = $derived(!limitMs ? "" : breaks.on > limitMs ? "over" : breaks.on >= limitMs * 0.9 ? "near" : "");
  /** Signs of tiredness while the contest is on: long without a break, or an hour on the air well under your rate. */
  let tired = $derived(!timed || (now >= start && now < end) ? fatigue(times, now, offMin) : null);

  const fmt = (n: number) => (n % 1 ? n.toFixed(1) : n.toLocaleString("en-AU"));
  let points = $derived(view.score.groups.reduce((a, g) => a + g.points, 0));
  let mults = $derived(view.score.groups.reduce((a, g) => a + g.mults, 0));
  let hasMults = $derived(!!view.contest.multiplier);

  let summaryText = $derived(
    [
      `${view.score.qsos.toLocaleString()} QSOs`,
      points && points !== view.score.qsos ? `${fmt(points)} pts` : "",
      hasMults ? `${mults} mults` : "",
      view.score.dupes ? `${view.score.dupes} dupes` : "",
    ]
      .filter(Boolean)
      .join(" · "),
  );

  let tallest = $derived(Math.max(1, ...r.hourly));
  let bandMax = $derived(Math.max(1, ...view.score.by_band.map(([, n]) => n)));

  /** How long since the last contact, as the logger says it: fine up to 10 minutes, then worse. */
  let lastText = $derived(
    r.sinceLast == null
      ? "No contacts yet"
      : r.sinceLast >= 1440
        ? "> 24 hrs"
        : r.sinceLast >= 60
          ? `${hm(r.sinceLast * 60_000)} ago`
          : `${r.sinceLast} min ago`,
  );
  let lastClass = $derived(r.sinceLast == null || r.sinceLast >= 30 ? "bad" : r.sinceLast >= 10 ? "warn" : "ok");

  /** Gray line at the station, from its grid square. */
  let home = $derived.by(() => {
    const ll = locatorToLatLon(view.setup.station.locator);
    return ll ? gray(ll.lat, ll.lon, new Date(now)) : null;
  });
  let them = $derived(place ? gray(place.lat, place.lon, new Date(now)) : null);

  function eventText(g: Gray): string {
    const bits: string[] = [];
    for (const e of [g.last, g.next]) {
      if (e) bits.push(`${e.kind === "sunrise" ? "↑" : "↓"} ${clockZ(e.at)}`);
    }
    return bits.join("  ");
  }

  /** "sunset in 3h 20m" or "sunrise 12 min ago": the nearest of the two. */
  function inText(g: Gray): string {
    if (g.nearest == null) return "";
    const m = Math.abs(g.nearest);
    const span = m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m} min`;
    const e = g.nearest >= 0 ? g.next : g.last;
    return `${e?.kind ?? "sun event"} ${g.nearest >= 0 ? `in ${span}` : `${span} ago`}`;
  }

  let both = $derived(!!home?.inGray && !!them?.inGray);

  let recentOwn = $derived(ownSpots.filter((s) => now - new Date(s.time).getTime() < 10 * 60_000));
  /** The latest by the spot's own time, which isn't always the last one to arrive. */
  let lastOwn = $derived(ownSpots.reduce<Spot | undefined>((a, s) => (!a || s.time > a.time ? s : a), undefined));
</script>

<section>
  <div class="head">
    <h3>Contest info</h3>
    {#if onpopout}<PopOutButton onclick={onpopout} />{/if}
  </div>

  <!-- Score at a glance; the full table is under it. -->
  <div class="summary" title="Claimed score: points {fmt(points)}{hasMults ? ` × ${mults} multipliers` : ''}">
    <span class="mono big">{fmt(view.score.total)}</span>
    <span class="muted">{summaryText}</span>
  </div>

  <h4>Rate</h4>
  <div class="tiles">
    <span class="tile" title="Contacts an hour at the rate of the last 10 minutes">
      <b class="mono">{r.last10}</b><i>10 MIN</i>
    </span>
    <span class="tile" title="Contacts in the last hour">
      <b class="mono">{r.last60}</b><i>1 HR</i>
    </span>
    <span class="tile" title="Contacts an hour over the last 100 contacts">
      <b class="mono">{r.last100 ?? "–"}</b><i>LAST 100</i>
    </span>
  </div>
  <div class="last {lastClass}" title="Time since the last contact">Last QSO <b>{lastText}</b></div>
  <svg class="bars" viewBox="0 0 120 34" preserveAspectRatio="none" role="img" aria-label="Contacts in each of the last 12 hours">
    {#each r.hourly as n, i (i)}
      <rect
        x={i * 10 + 1}
        width="8"
        y={34 - (n / tallest) * 30 - (n ? 0 : -1)}
        height={n ? (n / tallest) * 30 : 1}
        class:now={i === 11}
      >
        <title>{12 - 1 - i === 0 ? "This hour" : `${11 - i} hour${11 - i === 1 ? "" : "s"} ago`}: {n} QSOs</title>
      </rect>
    {/each}
  </svg>
  <p class="cap">
    QSOs per hour, last 12 hours
    <span class="acts">
      <button class="rategraph" onclick={() => (rateOpen = true)} title="Contacts per 10 minutes or per hour through the whole contest, with your best hour">Rate graph</button>
      <button class="rategraph" onclick={() => (reportOpen = true)} title="How the contest went: the score, each band, the rate hour by hour, time off, slow hours, where, dupes and the year before, to copy as text">Report</button>
      <button class="rategraph" onclick={() => (replayOpen = true)} title="Play the contest back, or go to any minute of it: the score, contacts, multipliers and rate then, against the year before">Replay</button>
    </span>
  </p>
  {#if rateOpen}
    <ContestRateDialog qsos={view.qsos} {start} minutes={view.contest.duration_minutes} onclose={() => (rateOpen = false)} />
  {/if}
  {#if reportOpen}
    <ContestReportDialog {view} onclose={() => (reportOpen = false)} />
  {/if}
  {#if replayOpen}
    <ScoreReplayDialog {view} onclose={() => (replayOpen = false)} />
  {/if}

  <h4>On and off time</h4>
  <div class="tiles two">
    <span class="tile" title="Time spent operating: gaps between contacts shorter than {offMin} minutes">
      <b class="mono">{hm(breaks.on)}</b><i>ON</i>
    </span>
    <span class="tile" title="Breaks: gaps of {offMin} minutes or more between contacts">
      <b class="mono">{hm(breaks.off)}</b><i>OFF</i>
    </span>
  </div>
  {#if limitMs}
    <p
      class="limit small"
      class:near={limitState === "near"}
      class:over={limitState === "over"}
      title="Single operators may be on the air {hm(limitMs)} of this contest, with breaks of at least {offMin} minutes. Multi-operator stations may usually work it all: check the rules."
    >
      {hm(breaks.on)} of {hm(limitMs)} on the air{limitState === "over"
        ? ": over the single-operator limit"
        : limitState === "near"
          ? `: ${hm(limitMs - breaks.on)} left`
          : ""}
    </p>
  {/if}
  {#if tired}
    <p
      class="small"
      class:muted={!tired.long}
      class:tiredwarn={tired.long}
      title="Time on the air since your last break of {offMin} minutes or more{tired.long ? ': four hours or more. A short break helps the rest of the contest' : ''}"
    >
      On for {hm(tired.since)} since your last break{tired.long ? ": time for a short one?" : ""}
    </p>
    {#if tired.slow}
      <p
        class="small tiredwarn"
        title="You've been on the air {tired.onLastHour} minutes of the last hour, but worked {tired.lastHour}, against your usual {Math.round(tired.usual)} an hour over your time on the air before that. Tired, a band closing, or a run gone quiet: a break, a band change or a cup of tea may help."
      >
        Rate down: {tired.lastHour} in the last hour against your usual {Math.round(tired.usual)}
      </p>
    {/if}
  {/if}
  {#if breaks.onBreak != null}
    <p class="note warn">On a break for {hm(breaks.onBreak * 60_000)}</p>
  {:else if breaks.longest}
    <p class="muted small">Longest break {hm(breaks.longest)}</p>
  {/if}
  {#if timed}
    <p class="muted small">
      {#if now < start}Starts in {hm(start - now)}
      {:else if now < end}Elapsed {hm(now - start)} · {hm(end - now)} left
      {:else}Contest over{/if}
    </p>
  {/if}

  <h4>Gray line</h4>
  {#if home}
    <div class="gray" class:in={home.inGray}>
      <span class="who">{view.setup.station.callsign || "You"}</span>
      <span class="mono">{eventText(home)}</span>
      {#if home.inGray}<span class="chip">GRAY LINE</span>{:else}<span class="muted">{home.day == null ? "no sunrise today" : home.day ? "day" : "night"}</span>{/if}
    </div>
    <p class="muted small">{inText(home)}</p>
  {:else}
    <p class="muted small">Enter your grid locator in Settings to see your gray line.</p>
  {/if}
  {#if them && place}
    <div class="gray" class:in={them.inGray}>
      <span class="who" title={place.country}>{place.country}</span>
      <span class="mono">{eventText(them)}</span>
      {#if them.inGray}<span class="chip">GRAY LINE</span>{:else}<span class="muted">{them.day == null ? "no sunrise today" : them.day ? "day" : "night"}</span>{/if}
    </div>
    {#if both}<p class="note ok">Both ends are in the gray line: a good time for a long-path or low-band contact.</p>{/if}
  {/if}

  {#if view.score.by_band.length}
    <h4>QSOs by band</h4>
    <div class="byband">
      {#each view.score.by_band as [band, n] (band)}
        <span class="b">{band}</span>
        <span class="track"><span class="fill" style:width="{(n / bandMax) * 100}%"></span></span>
        <span class="n mono">{n}</span>
      {/each}
    </div>
  {/if}

  {#if lastOwn}
    <h4>Spotted</h4>
    <p class="spotline" class:fresh={now - new Date(lastOwn.time).getTime() < 5 * 60_000}>
      <b>{clockZ(new Date(lastOwn.time))}</b> by {lastOwn.spotter} on <span class="mono">{lastOwn.freq_khz.toFixed(1)}</span>
      {#if recentOwn.length > 1}<span class="muted">· {recentOwn.length}× in 10 min</span>{/if}
    </p>
    {#if lastOwn.comment}<p class="muted small">{lastOwn.comment}</p>{/if}
  {/if}
</section>

<style>
  /* Time on the air against the single-operator limit: amber near it, red past it. */
  .limit {
    margin: 4px 0 0;
    color: var(--muted);
  }
  .limit.near {
    color: var(--warn);
  }
  .limit.over {
    color: var(--bad);
    font-weight: 700;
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
    gap: 5px;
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
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  h4 {
    margin: 8px 0 0;
    padding-top: 6px;
    border-top: 1px solid var(--border);
    font-size: 0.68rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--muted);
  }
  p {
    margin: 0;
    font-size: 0.85rem;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.75rem;
  }
  .summary {
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
  }
  .big {
    font-size: 1.5rem;
    font-weight: 700;
    color: var(--readout-fg);
    text-shadow: var(--glow);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }
  .tiles.two {
    grid-template-columns: repeat(2, 1fr);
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
    font-size: 1.2rem;
    line-height: 1.2;
    color: var(--readout-fg);
    text-shadow: var(--glow);
  }
  .tile i {
    font-style: normal;
    font-size: 0.58rem;
    letter-spacing: 0.08em;
    color: var(--readout-dim);
  }
  .last {
    display: flex;
    justify-content: space-between;
    padding: 2px 8px;
    border-radius: var(--radius);
    font-size: 0.8rem;
  }
  .last.ok {
    background: color-mix(in srgb, var(--ok) 18%, transparent);
    color: var(--ok);
  }
  .last.warn {
    background: color-mix(in srgb, var(--warn) 18%, transparent);
    color: var(--warn);
  }
  .last.bad {
    background: color-mix(in srgb, var(--bad) 22%, transparent);
    color: var(--bad);
  }
  .bars {
    width: 100%;
    height: 34px;
    margin-top: 2px;
  }
  .bars rect {
    fill: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .bars rect.now {
    fill: var(--accent);
  }
  .cap {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 8px;
    font-size: 0.65rem;
    color: var(--muted);
  }
  /* Rate graph, Report and Replay: together, alike, each on one line. */
  .cap .acts {
    display: flex;
    gap: 4px;
    margin-left: auto;
  }
  /* Fatigue: worth a look, not an alarm. */
  .tiredwarn {
    color: var(--warn, #f0b040);
    font-weight: 600;
  }
  .rategraph {
    font-size: 0.68rem;
    padding: 1px 8px;
    white-space: nowrap;
  }
  .note {
    font-size: 0.8rem;
    font-weight: 600;
  }
  .note.warn {
    color: var(--warn);
  }
  .note.ok {
    color: var(--ok);
  }
  .gray {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 0.85rem;
  }
  .who {
    font-weight: 700;
    max-width: 8em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip {
    padding: 0 6px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--panel);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.04em;
  }
  .byband {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 2px 6px;
    align-items: center;
    font-size: 0.78rem;
  }
  .byband .track {
    height: 8px;
    background: var(--readout-bg);
    border-radius: 4px;
    overflow: hidden;
  }
  .byband .fill {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .byband .n {
    text-align: right;
  }
  .spotline {
    font-size: 0.85rem;
  }
  /* Spotted in the last 5 minutes: red, and flashing. */
  .spotline.fresh {
    padding: 3px 6px;
    border: 1px solid #fff;
    border-radius: 4px;
    background: linear-gradient(180deg, #d63a1f, #a81c0a);
    color: #fff;
    animation: fresh 0.9s ease-in-out infinite;
  }
  .spotline.fresh .muted {
    color: #ffe0d8;
  }
  @keyframes fresh {
    50% {
      border-color: #ffd600;
      box-shadow: 0 0 0 3px rgb(255 214 0 / 0.65);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spotline.fresh {
      animation: none;
      border-color: #ffd600;
    }
  }
</style>
