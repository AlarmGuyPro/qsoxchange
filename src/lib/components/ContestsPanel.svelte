<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { ContestDef } from "$lib/api";
  import { calendar, exchangeText, modeNames, span, type Run } from "$lib/schedule";

  /** The contests on now and coming up, from each contest's rules for when it runs: for a contest heard on the air
   * that you don't know, what it is, what to send, and a log for it. Only the contests QSOXchange can log; the
   * calendars linked at the foot list the rest. */
  let {
    contests,
    onstart,
  }: {
    contests: ContestDef[];
    /** Open New log on this contest, at this running of it. */
    onstart?: (contest: ContestDef, start: Date) => void;
  } = $props();

  let now = $state(new Date());
  onMount(() => {
    const t = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(t);
  });
  let cal = $derived(calendar(contests, now, 7));

  const WA7BNM = "https://www.contestcalendar.com/";
  const ARRL = "https://www.arrl.org/contest-calendar";

  /** "Sat 26 Dec, 2:00 am", in this computer's time. */
  const local = (d: Date) => d.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
  const utc = (d: Date) => `${d.toISOString().slice(0, 16).replace("T", " ")} UTC`;
  const tip = (r: Run) =>
    `${r.contest.name}: ${local(r.start)} to ${local(r.end)} your time (${utc(r.start)} to ${utc(r.end)}). Bands: ${r.contest.bands.join(", ")}.`;
</script>

<section>
  <h3>Contests</h3>
  <h4>On now</h4>
  {#if cal.on.length}
    <ul>
      {#each cal.on as r (r.contest.id + r.start.getTime())}
        <li title={tip(r)}>
          <div class="top">
            <b>{r.contest.name}</b>
            <span class="when">{span(r.end.getTime() - now.getTime())} left</span>
          </div>
          <div class="what">
            <span title="What each station sends: listen for it">{exchangeText(r.contest)}</span>
            <span class="muted">· {modeNames(r.contest)}</span>
          </div>
          <div class="acts">
            {#if onstart}<button onclick={() => onstart(r.contest, r.start)} title="New log for {r.contest.name}, starting at this contest's start">Start a log</button>{/if}
            {#if r.contest.rules_url}<button class="link" onclick={() => openUrl(r.contest.rules_url)} title="The rules, in your browser">Rules</button>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted small">None of the contests QSOXchange knows is on now.</p>
  {/if}
  <h4>Coming up <span class="muted">(7 days)</span></h4>
  {#if cal.soon.length}
    <ul>
      {#each cal.soon as r (r.contest.id + r.start.getTime())}
        <li title={tip(r)}>
          <div class="top">
            <b>{r.contest.name}</b>
            <span class="when">in {span(r.start.getTime() - now.getTime())}</span>
          </div>
          <div class="what">
            <span>{local(r.start)}</span>
            <span class="muted">· {span(r.end.getTime() - r.start.getTime())} · {modeNames(r.contest)}</span>
          </div>
          <div class="what muted">{exchangeText(r.contest)}</div>
          <div class="acts">
            {#if onstart}<button onclick={() => onstart(r.contest, r.start)} title="New log for {r.contest.name}, starting at this contest's start">Start a log</button>{/if}
            {#if r.contest.rules_url}<button class="link" onclick={() => openUrl(r.contest.rules_url)} title="The rules, in your browser">Rules</button>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted small">None in the next 7 days.</p>
  {/if}
  <p class="more small">
    Every contest, including those QSOXchange can't log:
    <button class="link" onclick={() => openUrl(WA7BNM)}>WA7BNM Contest Calendar</button> ·
    <button class="link" onclick={() => openUrl(ARRL)}>ARRL Contest Calendar</button>
  </p>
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
  }
  h3 {
    margin: 0 0 2px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  h4 {
    margin: 4px 0 0;
    font-size: 0.72rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 0.8rem;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    padding: 5px 7px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
  }
  .top {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    align-items: baseline;
  }
  .when {
    font: 600 0.78rem ui-monospace, Menlo, monospace;
    color: var(--accent);
    white-space: nowrap;
  }
  .what {
    font-size: 0.8rem;
  }
  .acts {
    display: flex;
    gap: 8px;
    margin-top: 3px;
  }
  .acts button {
    font-size: 0.75rem;
    padding: 1px 8px;
  }
  button.link {
    all: unset;
    cursor: pointer;
    color: var(--accent);
    text-decoration: underline;
    font-size: inherit;
  }
  .acts button.link {
    font-size: 0.75rem;
    padding: 1px 0;
  }
  .more {
    margin-top: 4px;
    color: var(--muted);
  }
</style>
