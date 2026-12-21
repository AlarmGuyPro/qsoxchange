<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ContestRun, type LogView } from "$lib/api";
  import { BEHIND, FOR_MINUTES, targetStatus, type Target } from "$lib/pacetarget";

  /** Pace, as VK Contest Analyzer has it: this contest so far against the same contest in another year (the other
   * logs of it in this database), at the same point in the contest, and where this pace would finish. */
  let { view }: { view: LogView } = $props();

  let runs = $state<ContestRun[]>([]);
  let error = $state("");
  /** The other year chosen to compare with: the newest, until another is picked. */
  let chosen = $state<number | null>(null);
  let now = $state(Date.now());

  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });
  // Looked at again a moment after each contact.
  $effect(() => {
    void view.qsos.length;
    const t = setTimeout(
      () =>
        api
          .contestHistory()
          .then((r) => {
            runs = r;
            error = "";
          })
          .catch((e) => (error = String(e))),
      600,
    );
    return () => clearTimeout(t);
  });

  let current = $derived(runs.find((r) => r.current) ?? null);
  let others = $derived(runs.filter((r) => !r.current));
  let other = $derived(others.find((r) => r.log_id === chosen) ?? others[0] ?? null);

  let duration = $derived(view.contest.duration_minutes);
  let start = $derived(new Date(view.setup.start).getTime());
  /** Minutes into the contest: now, or the end once it's over. */
  let elapsed = $derived(Math.min(duration, Math.floor((now - start) / 60_000)));

  /** A run's contacts, multipliers and score at a minute of its contest. */
  function at(run: ContestRun | null, minute: number) {
    let last: [number, number, number, number] = [0, 0, 0, 0];
    for (const p of run?.points ?? []) {
      if (p[0] > minute) break;
      last = p;
    }
    return { qsos: last[1], mults: last[2], score: last[3] };
  }
  let mine = $derived(at(current, elapsed));
  let theirs = $derived(at(other, elapsed));
  let theirsEnd = $derived(at(other, duration));
  /** This hour and the same hour then. */
  let hourMine = $derived(mine.qsos - at(current, elapsed - 60).qsos);
  let hourTheirs = $derived(theirs.qsos - at(other, elapsed - 60).qsos);
  /** Where this pace would finish. */
  let projected = $derived(elapsed > 30 ? Math.round((mine.qsos / elapsed) * duration) : null);

  const year = (r: ContestRun) => new Date(r.start).getUTCFullYear();
  const signed = (n: number) => (n > 0 ? `+${n.toLocaleString()}` : n.toLocaleString());
  const pct = (a: number, b: number) => (b > 0 ? Math.round(((a - b) / b) * 100) : null);
  const hm = (m: number) => `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`;

  // A target: a score or QSOs to aim for, kept for each contest (next year's log of it starts with it too).
  const TARGET_KEY = "qsoxchange.pace.target";
  let targetKind = $state<"" | "score" | "qsos">("");
  let targetValue = $state<number | null>(null);
  $effect(() => {
    const id = view.contest.id;
    try {
      const t = (JSON.parse(localStorage.getItem(TARGET_KEY) ?? "{}") as Record<string, Target>)[id];
      targetKind = t?.kind ?? "";
      targetValue = t?.value ?? null;
    } catch {
      targetKind = "";
    }
  });
  function keepTarget() {
    try {
      const all = JSON.parse(localStorage.getItem(TARGET_KEY) ?? "{}") as Record<string, Target>;
      if (targetKind && targetValue && targetValue > 0) all[view.contest.id] = { kind: targetKind, value: targetValue };
      else delete all[view.contest.id];
      localStorage.setItem(TARGET_KEY, JSON.stringify(all));
    } catch {
      // Not kept: set again next time.
    }
  }
  let target = $derived<Target | null>(targetKind && targetValue && targetValue > 0 ? { kind: targetKind, value: targetValue } : null);
  let status = $derived(target ? targetStatus(target, current, elapsed, duration, other) : null);
  const amount = (n: number) => Math.round(n).toLocaleString();

  /** Contacts an hour: over the last hour, and on average so far. */
  let rateAvg = $derived(elapsed > 0 ? Math.round((mine.qsos / elapsed) * 60) : 0);

  // The chart: contacts over the contest, this time and the other year's. Drawn to fill the panel's width.
  const W = 300;
  const H = 100;
  let top = $derived(scaleTop(Math.max(10, theirsEnd.qsos, projected ?? 0, mine.qsos)));
  /** A round top for the chart's scale. */
  function scaleTop(v: number): number {
    for (let m = 10; ; m *= 10) for (const k of [1, 2, 5]) if (m * k >= v) return m * k;
  }
  const x = (m: number) => (Math.max(0, Math.min(duration, m)) / duration) * W;
  const y = (n: number) => H - (n / top) * H;
  function line(run: ContestRun | null, upTo: number): string {
    if (!run?.points.length) return "";
    const pts = run.points.filter((p) => p[0] <= upTo);
    if (!pts.length) return "";
    // A step for each contact: flat until it, then up.
    let d = `M0,${H}`;
    for (const p of pts) d += ` L${x(p[0]).toFixed(1)},${y(p[1] - 1).toFixed(1)} L${x(p[0]).toFixed(1)},${y(p[1]).toFixed(1)}`;
    return d + ` L${x(upTo).toFixed(1)},${y(pts[pts.length - 1][1]).toFixed(1)}`;
  }
  /** The area under this time's line. */
  let area = $derived.by(() => {
    const d = line(current, Math.max(0, elapsed));
    return d ? `${d} L${x(Math.max(0, elapsed)).toFixed(1)},${H} Z` : "";
  });
  const hours = (m: number) => `${Math.round(m / 60)}h`;

  // Hovering over the chart: how it stood at that minute, and the rate then (the hour up to it), this time and then.
  let hover = $state<number | null>(null);
  function point(e: PointerEvent) {
    const box = (e.currentTarget as SVGElement).getBoundingClientRect();
    hover = Math.round(Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)) * duration);
  }
  /** At a minute: the contacts and multipliers by then, and in the hour up to it. */
  function then(run: ContestRun | null, m: number) {
    const a = at(run, m);
    return { ...a, hour: a.qsos - at(run, m - 60).qsos };
  }
  let read = $derived.by(() => {
    if (hover == null) return null;
    const m = hover;
    return { m, mine: m <= elapsed ? then(current, m) : null, theirs: other ? then(other, m) : null };
  });
</script>

<section>
  <h3>Pace</h3>
  {#if error}
    <p class="muted small">{error}</p>
  {:else if !current}
    <p class="muted small">…</p>
  {:else if elapsed < 0}
    <p class="muted">The contest hasn't started.</p>
  {:else}
    {@const dq = other ? mine.qsos - theirs.qsos : null}
    {@const dm = other ? mine.mults - theirs.mults : null}
    {@const dh = other ? hourMine - hourTheirs : null}
    <div class="stats">
      <div class="stat" title="Your valid contacts so far{other ? `, against ${theirs.qsos.toLocaleString()} at this point in ${year(other)}` : ''}">
        <b>{mine.qsos.toLocaleString()}</b><span>QSOs</span>
        {#if dq != null}<i class:ahead={dq > 0} class:behind={dq < 0}>{signed(dq)}</i>{/if}
      </div>
      <div class="stat" title="Your multipliers so far{other ? `, against ${theirs.mults} at this point in ${year(other)}` : ''}">
        <b>{mine.mults.toLocaleString()}</b><span>Mults</span>
        {#if dm != null}<i class:ahead={dm > 0} class:behind={dm < 0}>{signed(dm)}</i>{/if}
      </div>
      <div class="stat" title="Valid contacts in the last 60 minutes of the contest{other ? `, against ${hourTheirs} in the same hour in ${year(other)}` : ''}">
        <b>{hourMine}</b><span>Last hour</span>
        {#if dh != null}<i class:ahead={dh > 0} class:behind={dh < 0}>{signed(dh)}</i>{/if}
      </div>
      <div class="stat" title="Valid contacts an hour, on average, since the contest started">
        <b>{rateAvg}</b><span>Avg / hour</span>
      </div>
    </div>
    <div class="target small">
      <span class="muted">Target</span>
      <select
        bind:value={targetKind}
        onchange={keepTarget}
        aria-label="Target"
        title="A score or a number of QSOs to aim for: expected through the contest along the other year's run where there is one, otherwise evenly"
      >
        <option value="">None</option>
        <option value="score">Score</option>
        <option value="qsos">QSOs</option>
      </select>
      {#if targetKind}
        <input class="mono" type="number" min="1" step="1" bind:value={targetValue} onchange={keepTarget} aria-label="Target {targetKind === 'score' ? 'score' : 'QSOs'}" />
        {#if other}
          <button
            onclick={() => {
              targetValue = Math.round(theirsEnd[targetKind as "score" | "qsos"] * 1.05);
              keepTarget();
            }}
            title="5% more than {year(other)} finished on">Beat {year(other)}</button
          >
        {/if}
      {/if}
    </div>
    {#if status && target}
      <p class="small" title="Where the target expects you by now: along {other ? `${year(other)}'s run` : 'the contest, evenly'}">
        Expected {amount(status.expected)} by now:
        <b class:ahead={status.diff >= 0} class:behind={status.diff < 0}
          >{status.diff >= 0 ? "+" : ""}{amount(status.diff)} ({status.share >= 0 ? "+" : ""}{Math.round(status.share * 100)}%)</b
        >
      </p>
      {#if status.alarm}
        <p class="alarm" role="status" title="More than {Math.round(BEHIND * 100)}% under the target now, and {FOR_MINUTES} minutes ago too">
          Behind your target for {FOR_MINUTES} minutes or more: {Math.round(-status.share * 100)}% under it
        </p>
      {/if}
    {/if}
    <p class="small" title="How long since the contest started (up to its end)">
      <span class="muted">{hm(Math.max(0, elapsed))} of {hm(duration)}</span>
      {#if projected != null && elapsed < duration}
        · <span title="Your contacts so far, at the same rate per minute to the end of the contest">at this pace, about <b>{projected.toLocaleString()}</b> QSOs by the end</span>
      {/if}
    </p>
    {#if other}
      {@const ds = pct(mine.score, theirs.score)}
      <p class="small">
        <span class="muted">Against</span>
        {#if others.length > 1}
          <select bind:value={chosen} aria-label="Compare with">
            {#each others as r (r.log_id)}<option value={r.log_id}>{year(r)} · {r.name}</option>{/each}
          </select>
        {:else}
          <b>{year(other)}</b> <span class="muted">({other.name})</span>
        {/if}
        {#if ds != null}
          ·
          <span
            class:ahead={ds > 0}
            class:behind={ds < 0}
            title="The score against {year(other)}'s at this point: {Math.round(mine.score).toLocaleString()} now, {Math.round(theirs.score).toLocaleString()} then (points times multipliers along the way, close to the contest's own)"
            >{ds > 0 ? "+" : ""}{ds}% score</span
          >
        {/if}
        · <span class="muted" title="Where {year(other)}'s log of this contest ended up">finished on {theirsEnd.qsos.toLocaleString()} QSOs, {theirsEnd.mults} mults</span>
      </p>
    {/if}
    <div class="chart">
      <span class="axis top">{top.toLocaleString()}</span>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <svg
        viewBox="0 0 {W} {H}"
        preserveAspectRatio="none"
        role="img"
        aria-label="Contacts over the contest: hover for the rate at any time"
        onpointermove={point}
        onpointerleave={() => (hover = null)}
      >
        {#each [0.25, 0.5, 0.75] as f (f)}<line class="grid" x1="0" x2={W} y1={H * f} y2={H * f} />{/each}
        {#if other}<path class="then" d={line(other, duration)} />{/if}
        {#if area}<path class="area" d={area} />{/if}
        <path class="now" d={line(current, Math.max(0, elapsed))} />
        <line class="here" x1={x(Math.max(0, elapsed))} x2={x(Math.max(0, elapsed))} y1="0" y2={H} />
        {#if read}<line class="hover" x1={x(read.m)} x2={x(read.m)} y1="0" y2={H} />{/if}
      </svg>
      {#if read}
        {@const left = read.m / duration > 0.55}
        <div class="readout" class:left style:left={left ? null : `calc(${(read.m / duration) * 100}% + 8px)`} style:right={left ? `calc(${(1 - read.m / duration) * 100}% + 8px)` : null}>
          <b>{hm(read.m)} in</b>
          {#if read.mine}
            <span class="now"><b>{read.mine.hour}</b>/hr · {read.mine.qsos.toLocaleString()} QSOs · {read.mine.mults} mults</span>
          {:else}
            <span class="muted">Not there yet</span>
          {/if}
          {#if read.theirs && other}
            <span class="then">{year(other)}: <b>{read.theirs.hour}</b>/hr · {read.theirs.qsos.toLocaleString()} QSOs · {read.theirs.mults} mults</span>
          {/if}
        </div>
      {/if}
      <span class="axis left">0h</span>
      <span class="axis right">{hours(duration)}</span>
    </div>
    <!-- Everything down to the legend is kept in sight: the panel is no shorter. -->
    <p class="legend small" data-keep>
      <span><i class="key now"></i>This time</span>
      <span class="muted">Hover the chart for the rate at any time</span>
      {#if other}<span><i class="key then"></i>{year(other)}</span>{:else}<span class="muted"
          >No earlier year of this contest in your database to compare with (Log › Import one).</span
        >{/if}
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
    gap: 4px;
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
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(70px, 1fr));
    gap: 6px;
  }
  .stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 5px 4px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .stat b {
    font: 700 1.35rem ui-monospace, Menlo, monospace;
    color: var(--accent);
  }
  .stat span {
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .stat i {
    font-style: normal;
    font-weight: 700;
    font-size: 0.8rem;
  }
  .ahead {
    color: var(--ok);
  }
  .behind {
    color: var(--bad);
  }
  .small {
    font-size: 0.8rem;
  }
  select {
    font-size: 0.8rem;
  }
  .target {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .target input {
    width: 8em;
    font-size: 0.8rem;
  }
  .target button {
    font-size: 0.75rem;
    padding: 1px 8px;
  }
  .alarm {
    padding: 3px 7px;
    border-radius: 4px;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent);
  }
  /* The chart fills the width, with its scale at the corners. */
  .chart {
    position: relative;
    padding: 12px 0 14px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .chart svg {
    display: block;
    width: 100%;
    height: 100px;
  }
  .chart path,
  .chart line {
    vector-effect: non-scaling-stroke;
  }
  .chart path {
    fill: none;
  }
  .chart .now {
    stroke: var(--accent);
    stroke-width: 2.5;
  }
  .chart .area {
    fill: color-mix(in srgb, var(--accent) 18%, transparent);
    stroke: none;
  }
  .chart .then {
    stroke: var(--muted);
    stroke-width: 1.8;
    stroke-dasharray: 5 4;
  }
  .chart .grid {
    stroke: color-mix(in srgb, var(--muted) 20%, transparent);
    stroke-width: 1;
  }
  .chart .here {
    stroke: var(--label);
    stroke-width: 1;
    stroke-dasharray: 2 3;
  }
  .chart svg {
    cursor: crosshair;
  }
  .chart .hover {
    stroke: var(--fg);
    stroke-width: 1;
  }
  /* The figures at the minute hovered, beside its line. */
  .readout {
    position: absolute;
    top: 14px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 4px 7px;
    font-size: 0.75rem;
    white-space: nowrap;
    pointer-events: none;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.35);
  }
  .readout .now b {
    color: var(--accent);
  }
  .readout .then {
    color: var(--muted);
  }
  .axis {
    position: absolute;
    font: 0.68rem ui-monospace, Menlo, monospace;
    color: var(--muted);
  }
  .axis.top {
    top: 0;
    left: 4px;
  }
  .axis.left {
    bottom: 0;
    left: 4px;
  }
  .axis.right {
    bottom: 0;
    right: 4px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    align-items: center;
  }
  .key {
    display: inline-block;
    width: 16px;
    height: 0;
    margin-right: 5px;
    vertical-align: middle;
    border-top: 2.5px solid var(--accent);
  }
  .key.then {
    border-top: 2px dashed var(--muted);
  }
</style>
