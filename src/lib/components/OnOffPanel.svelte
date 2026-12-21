<script lang="ts">
  import type { LogView } from "$lib/api";
  import { fatigue, hm, onOff } from "$lib/contestinfo";

  /** On and off time: time operating and time on breaks, against a single operator's limit where the rules have one;
   * the break you're on, or the longest; signs of tiredness while the contest is on; and the time elapsed and left. */
  let { view }: { view: LogView } = $props();

  // Ticks over, so a break and the time left stay current without a new contact.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(timer);
  });

  let start = $derived(new Date(view.setup.start).getTime());
  let end = $derived(start + view.contest.duration_minutes * 60_000);
  let timed = $derived(view.contest.duration_minutes > 0);
  /** Contact times, not counting dupes or invalid ones. */
  let times = $derived(
    view.qsos
      .filter((q) => !q.qtc && !q.dupe && !q.invalid)
      .map((q) => new Date(q.time).getTime())
      .sort((a, b) => a - b),
  );
  /** A gap this long between contacts is off time: 30 minutes, or longer where the rules say so. */
  let offMin = $derived(view.contest.min_off_minutes ?? 30);
  let breaks = $derived(onOff(times, timed ? Math.min(now, end) : now, offMin));
  /** Single operators' limit on time on the air, if the contest has one, and how close to it: past 90% amber, over red. */
  let limitMs = $derived((view.contest.max_on_minutes ?? 0) * 60_000);
  let limitState = $derived(!limitMs ? "" : breaks.on > limitMs ? "over" : breaks.on >= limitMs * 0.9 ? "near" : "");
  /** Signs of tiredness while the contest is on: long without a break, or an hour on the air well under your rate. */
  let tired = $derived(!timed || (now >= start && now < end) ? fatigue(times, now, offMin) : null);
</script>

<section>
  <h3>On and off time</h3>
  <div class="tiles">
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
  .small {
    font-size: 0.75rem;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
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
  /* Time on the air against the single-operator limit: amber near it, red past it. */
  .limit {
    color: var(--muted);
  }
  .limit.near {
    color: var(--warn);
  }
  .limit.over {
    color: var(--bad);
  }
  /* Fatigue: worth a look, not an alarm. */
  .tiredwarn {
    color: var(--warn);
    font-weight: 600;
  }
  .note {
    font-size: 0.8rem;
    font-weight: 600;
  }
  .note.warn {
    color: var(--warn);
  }
</style>
