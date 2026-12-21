<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, type ContestRun, type LogView } from "$lib/api";
  import { momentAt, runAt } from "$lib/replay";
  import { fatigue, hm as clockHm } from "$lib/contestinfo";

  /** Score replay: the contest played back, or stood still at any minute: the score, contacts, multipliers and rate
   * then, against the year before at the same point; the score over the contest with where you are on it; each
   * band's contacts; and the latest contacts, new multipliers marked. As in VK Contest Analyzer. */
  let { view, onclose }: { view: LogView; onclose: () => void } = $props();

  let runs = $state<ContestRun[]>([]);
  let error = $state("");
  $effect(() => {
    api
      .contestHistory()
      .then((r) => (runs = r))
      .catch((e) => (error = String(e)));
  });
  let current = $derived(runs.find((r) => r.current) ?? null);
  let others = $derived(runs.filter((r) => !r.current));
  let chosen = $state<number | null>(null);
  let other = $derived(others.find((r) => r.log_id === chosen) ?? others[0] ?? null);

  let start = $derived(Date.parse(view.setup.start));
  /** The replay's length: the contest's, or to the last contact for one without a set length. */
  let length = $derived(Math.max(60, view.contest.duration_minutes || (current?.points.at(-1)?.[0] ?? 0) + 10));

  let minute = $state(0);
  let playing = $state(false);
  /** Contest minutes a second of replay. */
  let speed = $state(60);
  const SPEEDS = [
    [10, "10 min/s"],
    [60, "1 h/s"],
    [240, "4 h/s"],
  ] as const;

  $effect(() => {
    if (!playing) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function step(t) {
      const next = minute + ((t - last) / 1000) * speed;
      last = t;
      if (next >= length) {
        minute = length;
        playing = false;
        return;
      }
      minute = next;
      frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  });
  function play() {
    if (minute >= length) minute = 0;
    playing = !playing;
  }

  let m = $derived(Math.floor(minute));
  let mine = $derived(runAt(current, m));
  let theirs = $derived(runAt(other, m));
  let moment = $derived(momentAt(view.qsos, start, m, view.contest.bands));
  let theirsHour = $derived(other ? runAt(other, m).qsos - runAt(other, m - 60).qsos : 0);
  /** Fatigue as it was at that minute: as Contest info shows it while the contest is on. */
  let times = $derived(
    view.qsos
      .filter((q) => !q.qtc && !q.dupe && !q.invalid)
      .map((q) => Date.parse(q.time))
      .sort((a, b) => a - b),
  );
  let tired = $derived(fatigue(times, start + m * 60_000, view.contest.min_off_minutes ?? 30));

  // The score over the contest, this time and the other year's.
  const W = 720;
  const H = 130;
  let top = $derived(Math.max(10, current?.points.at(-1)?.[3] ?? 0, other ? runAt(other, length).score : 0) * 1.05);
  const x = (min: number) => (Math.max(0, Math.min(length, min)) / length) * W;
  const y = (score: number) => H - (score / top) * H;
  function line(run: ContestRun | null): string {
    if (!run?.points.length) return "";
    let d = `M0,${H}`;
    for (const p of run.points) d += ` L${x(p[0]).toFixed(1)},${y(p[3]).toFixed(1)}`;
    return d;
  }
  /** Click or drag on the chart to go to that minute. */
  function seek(e: PointerEvent) {
    if (e.buttons !== 1 && e.type !== "pointerdown") return;
    const box = (e.currentTarget as SVGElement).getBoundingClientRect();
    minute = Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)) * length;
  }

  const clock = (min: number) => `${new Date(start + min * 60_000).toISOString().slice(11, 16)}Z`;
  const hm = (min: number) => `${Math.floor(min / 60)}h${String(Math.floor(min % 60)).padStart(2, "0")}`;
  const signed = (n: number) => (n > 0 ? `+${Math.round(n).toLocaleString()}` : Math.round(n).toLocaleString());
  const year = (r: ContestRun) => new Date(r.start).getUTCFullYear();
  let topBand = $derived(Math.max(1, ...moment.bands.map(([, n]) => n)));
</script>

<Modal title="Score replay: {view.contest.name}" {onclose} wide>
  {#if error}
    <p class="muted">{error}</p>
  {:else}
    <div class="controls">
      <button class="play" onclick={play} title={playing ? "Pause" : "Play the contest back"}>{playing ? "❚❚ Pause" : "▶ Play"}</button>
      <input type="range" min="0" max={length} step="1" bind:value={minute} oninput={() => (playing = false)} aria-label="Minute of the contest" />
      <span class="mono when" title="Time into the contest, and the UTC time then">{hm(m)} · {clock(m)}</span>
      <select bind:value={speed} aria-label="Replay speed" title="How much of the contest a second of replay covers">
        {#each SPEEDS as [v, label] (v)}<option value={v}>{label}</option>{/each}
      </select>
    </div>

    <div class="stats">
      <div class="stat big"><b>{Math.round(mine.score).toLocaleString()}</b><span>Score</span>{#if other}<i class:ahead={mine.score > theirs.score} class:behind={mine.score < theirs.score}>{signed(mine.score - theirs.score)}</i>{/if}</div>
      <div class="stat"><b>{mine.qsos.toLocaleString()}</b><span>QSOs</span>{#if other}<i class:ahead={mine.qsos > theirs.qsos} class:behind={mine.qsos < theirs.qsos}>{signed(mine.qsos - theirs.qsos)}</i>{/if}</div>
      <div class="stat"><b>{mine.mults}</b><span>Mults</span>{#if other}<i class:ahead={mine.mults > theirs.mults} class:behind={mine.mults < theirs.mults}>{signed(mine.mults - theirs.mults)}</i>{/if}</div>
      <div class="stat" title="Valid contacts in the hour up to then"><b>{moment.hour}</b><span>Last hour</span>{#if other}<i class:ahead={moment.hour > theirsHour} class:behind={moment.hour < theirsHour}>{signed(moment.hour - theirsHour)}</i>{/if}</div>
    </div>
    {#if other}
      <p class="small muted">
        Against
        {#if others.length > 1}
          <select bind:value={chosen} aria-label="Compare with">
            {#each others as r (r.log_id)}<option value={r.log_id}>{year(r)} · {r.name}</option>{/each}
          </select>
        {:else}
          {year(other)} ({other.name})
        {/if}
        at the same point: {Math.round(theirs.score).toLocaleString()} points, {theirs.qsos.toLocaleString()} QSOs, {theirs.mults} mults.
      </p>
    {/if}

    <p class="fatigue small" title="As Contest info showed it then: time on the air since the last break of {view.contest.min_off_minutes ?? 30} minutes or more, and the last hour against your usual rate">
      {#if !tired}
        <span class="muted">On a break, or not on the air yet.</span>
      {:else}
        <span class:warn={tired.long}>On for {clockHm(tired.since)} since the last break{tired.long ? ": time for a short one" : ""}</span>
        {#if tired.slow}
          · <span class="warn">Rate down: {tired.lastHour} in the hour against the usual {Math.round(tired.usual)}</span>
        {/if}
      {/if}
    </p>

    <div class="chart">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label="The score over the contest: click to go to a time" onpointerdown={seek} onpointermove={seek}>
        {#each [0.25, 0.5, 0.75] as f (f)}<line class="grid" x1="0" x2={W} y1={H * f} y2={H * f} />{/each}
        {#if other}<path class="then" d={line(other)} />{/if}
        <path class="now" d={line(current)} />
        <line class="cursor" x1={x(minute)} x2={x(minute)} y1="0" y2={H} />
      </svg>
      <div class="axis"><span>0h</span><span>score, {Math.round(top).toLocaleString()} at the top{other ? `; ${year(other)} dashed` : ""}</span><span>{hm(length)}</span></div>
    </div>

    <div class="cols">
      <section>
        <h4>By band</h4>
        {#each moment.bands as [band, n] (band)}
          <div class="bar"><span class="mono">{band}</span><i style:width="{(n / topBand) * 100}%"></i><b>{n}</b></div>
        {:else}
          <p class="small muted">No contacts yet.</p>
        {/each}
      </section>
      <section>
        <h4>Latest</h4>
        <ul>
          {#each moment.latest as q (q.id)}
            <li class:dupe={q.dupe || !!q.invalid}>
              <span class="mono muted">{q.time.slice(11, 16)}</span>
              <b class="mono">{q.call}</b>
              <span class="muted">{q.band} {q.mode}</span>
              {#if q.new_mult}<span class="mult" title={q.mult ? `New multiplier: ${q.mult}` : "New multiplier"}>MULT</span>{/if}
              {#if q.dupe}<span class="muted">dupe</span>{:else if q.invalid}<span class="muted">not counted</span>{/if}
            </li>
          {:else}
            <li class="muted">No contacts yet.</li>
          {/each}
        </ul>
      </section>
    </div>
  {/if}
  {#snippet footer()}
    <button onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .controls {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .controls input[type="range"] {
    flex: 1;
  }
  .play {
    min-width: 84px;
  }
  .when {
    font-size: 0.85rem;
    white-space: nowrap;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: 6px;
    margin-top: 10px;
  }
  .stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 6px 4px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
  }
  .stat b {
    font: 700 1.25rem ui-monospace, Menlo, monospace;
    color: var(--accent);
  }
  .stat.big b {
    font-size: 1.5rem;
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
    margin: 6px 0 0;
    font-size: 0.8rem;
  }
  .chart {
    margin-top: 10px;
  }
  .fatigue .warn {
    color: var(--warn);
    font-weight: 600;
  }
  .chart svg {
    display: block;
    width: 100%;
    height: 130px;
    cursor: crosshair;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .chart path,
  .chart line {
    vector-effect: non-scaling-stroke;
    fill: none;
  }
  .now {
    stroke: var(--accent);
    stroke-width: 2.5;
  }
  .then {
    stroke: var(--muted);
    stroke-width: 1.8;
    stroke-dasharray: 5 4;
  }
  .grid {
    stroke: color-mix(in srgb, var(--muted) 20%, transparent);
  }
  .cursor {
    stroke: var(--fg);
    stroke-width: 1.5;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    font: 0.7rem ui-monospace, Menlo, monospace;
    color: var(--muted);
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 4px 18px;
  }
  h4 {
    margin: 12px 0 4px;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .bar {
    display: grid;
    grid-template-columns: 3.5em 1fr 3.5em;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    margin: 2px 0;
  }
  .bar i {
    display: block;
    height: 10px;
    border-radius: 2px;
    background: var(--accent);
    transition: width 0.15s linear;
  }
  .bar b {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 0.82rem;
  }
  li {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 1px 0;
  }
  li.dupe b {
    text-decoration: line-through;
    opacity: 0.6;
  }
  .mult {
    font-size: 0.68rem;
    font-weight: 700;
    padding: 0 5px;
    border-radius: 3px;
    color: var(--panel);
    background: var(--accent);
  }
</style>
