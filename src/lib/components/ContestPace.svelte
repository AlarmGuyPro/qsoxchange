<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ContestRun, type LogView } from "$lib/api";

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

  // The chart: contacts over the contest, this time and the other year's.
  const W = 260;
  const H = 70;
  let top = $derived(Math.max(10, theirsEnd.qsos, projected ?? 0, mine.qsos));
  function line(run: ContestRun | null, upTo: number): string {
    if (!run?.points.length) return "";
    const x = (m: number) => ((Math.max(0, Math.min(duration, m)) / duration) * W).toFixed(1);
    const y = (n: number) => (H - (n / top) * H).toFixed(1);
    const pts = run.points.filter((p) => p[0] <= upTo);
    return `M0,${H} ` + pts.map((p) => `L${x(p[0])},${y(p[1])}`).join(" ") + (pts.length ? ` L${x(upTo)},${y(pts[pts.length - 1][1])}` : "");
  }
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
    <p class="muted small">{hm(Math.max(0, elapsed))} in · {mine.qsos.toLocaleString()} QSOs · {mine.mults} mults</p>
    {#if other}
      {@const dq = mine.qsos - theirs.qsos}
      {@const dm = mine.mults - theirs.mults}
      {@const ds = pct(mine.score, theirs.score)}
      <p class="vs">
        <span class:ahead={dq > 0} class:behind={dq < 0}>{signed(dq)} QSOs</span>
        <span class:ahead={dm > 0} class:behind={dm < 0}>{signed(dm)} mults</span>
        {#if ds != null}<span class:ahead={ds > 0} class:behind={ds < 0}>{ds > 0 ? "+" : ""}{ds}% score</span>{/if}
      </p>
      <p class="muted small">
        against
        {#if others.length > 1}
          <select bind:value={chosen} aria-label="Compare with">
            {#each others as r (r.log_id)}<option value={r.log_id}>{year(r)} · {r.name}</option>{/each}
          </select>
        {:else}
          {year(other)} ({other.name})
        {/if}
        at this point · this hour {hourMine} against {hourTheirs}
      </p>
    {:else}
      <p class="muted small">
        No other year of this contest in your database yet. Import an earlier log of it (Log › Import) to see how you're
        going against it.
      </p>
    {/if}
    <svg viewBox="0 0 {W} {H}" class="chart" data-keep role="img" aria-label="Contacts over the contest, against the other year">
      {#if other}<path class="then" d={line(other, duration)} />{/if}
      <path class="now" d={line(current, elapsed)} />
      <line class="here" x1={(Math.max(0, elapsed) / duration) * W} x2={(Math.max(0, elapsed) / duration) * W} y1="0" y2={H} />
    </svg>
    <p class="muted small">
      {#if projected != null}At this pace: about {projected.toLocaleString()} QSOs by the end.{/if}
      {#if other}{year(other)} finished on {theirsEnd.qsos.toLocaleString()} QSOs, {theirsEnd.mults} mults.{/if}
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
  .vs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    font-weight: 700;
    font-size: 1.05rem;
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
  .chart {
    width: 100%;
    height: 70px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border-radius: 3px;
  }
  .chart path {
    fill: none;
    stroke-width: 1.6;
  }
  .chart .now {
    stroke: var(--accent);
  }
  .chart .then {
    stroke: var(--muted);
    stroke-dasharray: 3 3;
  }
  .chart .here {
    stroke: var(--border);
    stroke-width: 1;
  }
</style>
