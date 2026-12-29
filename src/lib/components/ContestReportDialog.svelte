<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, errorText, type ContestRun, type LogView } from "$lib/api";
  import { hm } from "$lib/contestinfo";
  import { contestReport, openings, reportText } from "$lib/contestreport";
  import { standalonePage } from "$lib/htmlexport";
  import { isMobile } from "$lib/platform";
  import { saveOnPhone } from "$lib/phonefiles";
  import { save } from "@tauri-apps/plugin-dialog";

  /** How the contest went, after it (or so far, during it): the score, each band, the rate hour by hour, time on
   * and off, the slow hours, the operators, where the contacts were, dupes, and the year before. As text, to paste
   * into a soapbox or a club report. */
  let { view, onclose }: { view: LogView; onclose: () => void } = $props();

  let history = $state<ContestRun[]>([]);
  $effect(() => {
    api
      .contestHistory()
      .then((h) => (history = h))
      .catch(() => (history = []));
  });

  let r = $derived(
    contestReport({
      qsos: view.qsos,
      score: view.score,
      call: view.setup.station.callsign,
      contest: view.contest,
      start: Date.parse(view.setup.start),
      history,
    }),
  );

  const PALETTE = ["#64b5f6", "#81c784", "#ffb74d", "#e57373", "#ba68c8", "#4dd0e1", "#fff176", "#a1887f", "#90a4ae", "#f06292"];
  let bandColour = $derived(Object.fromEntries(r.bands.map((b, i) => [b.band, PALETTE[i % PALETTE.length]])));

  const W = 720;
  const H = 150;
  let top = $derived(Math.max(5, ...r.hours.map((h) => h.qsos)));
  let slowAt = $derived(new Set(r.slow.map((h) => h.at)));
  let hover = $state<number | null>(null);

  const local = (t: number) => new Date(t).toLocaleString(undefined, { weekday: "short", hour: "numeric", minute: "2-digit" });
  const z = (t: number) => `${new Date(t).toISOString().slice(11, 16)}Z`;
  const signed = (n: number) => (n > 0 ? `+${n.toLocaleString()}` : n.toLocaleString());

  // When each band was open: band by hour, to all continents or one.
  let cont = $state("");
  let grid = $derived(openings(view.qsos, r.start, r.hours.length, view.contest.bands, cont));
  let gridTop = $derived(Math.max(1, ...grid.flatMap((g) => g.counts)));
  const CONTINENTS: Record<string, string> = { EU: "Europe", NA: "North America", SA: "South America", AS: "Asia", AF: "Africa", OC: "Oceania" };

  /** The report as a page of its own, as it shows here. */
  let content = $state<HTMLElement>();
  let saving = $state(false);
  let saved = $state("");
  async function savePage() {
    if (!content) return;
    saving = true;
    saved = "";
    try {
      const call = view.setup.station.callsign;
      const year = new Date(r.start).getUTCFullYear();
      const html = standalonePage(`${r.contest} ${year}: ${call}`, `Contest report from QSOXchange, ${new Date().toISOString().slice(0, 10)}`, content);
      const name = `${call.replace(/\//g, "_")}-${view.contest.id}-${year}-report.html`;
      if (isMobile) {
        const where = await saveOnPhone(name, "text/html", (p) => api.saveHtml(p, html));
        saved = where ? `Saved to ${where}` : "";
      } else {
        const path = await save({ title: "Save the report as a web page", defaultPath: name, filters: [{ name: "Web page", extensions: ["html"] }] });
        if (!path) return;
        const file = /\.html?$/i.test(path) ? path : `${path}.html`;
        await api.saveHtml(file, html);
        saved = `Saved to ${file}`;
      }
    } catch (e) {
      saved = errorText(e);
    } finally {
      saving = false;
    }
  }

  let copied = $state(false);
  async function copy() {
    await navigator.clipboard.writeText(reportText(r));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<Modal title="Contest report: {r.contest}" {onclose} wide>
  <div class="content" bind:this={content}>
  <div class="stats">
    <div class="stat big" title="The claimed score, by the contest's rules"><b>{r.total.toLocaleString()}</b><span>Score</span></div>
    <div class="stat" title="Valid contacts"><b>{r.qsos.toLocaleString()}</b><span>QSOs</span></div>
    <div class="stat"><b>{r.points.toLocaleString()}</b><span>Points</span></div>
    <div class="stat"><b>{r.mults}</b><span>Mults</span></div>
    <div class="stat" title="Dupes, and contacts the rules don't count"><b>{r.dupes} / {r.invalid}</b><span>Dupes / invalid</span></div>
    <div class="stat" title="Time between contacts less than a break apart, and breaks of {view.contest.min_off_minutes ?? 30} minutes or more">
      <b>{hm(r.on)}</b><span>On ({hm(r.off)} off)</span>
    </div>
    <div class="stat" title="Valid contacts an hour, over your time on the air"><b>{Math.round(r.rate)}</b><span>QSOs / hour on</span></div>
    {#if r.best60}
      <div class="stat" title="The most contacts in any 60 minutes, not just on the hour"><b>{r.best60.n}</b><span>Best 60 min, {z(r.best60.at)}</span></div>
    {/if}
    {#if r.best10}
      <div class="stat" title="The most contacts in any 10 minutes, and that as an hour's rate"><b>{r.best10.n}</b><span>Best 10 min ({r.best10.n * 6}/hr)</span></div>
    {/if}
  </div>

  {#if r.lastYear}
    {@const ly = r.lastYear}
    <p class="vs" title="Against your log of {ly.name}, at its end">
      Against {ly.year}:
      <span class:ahead={r.qsos > ly.qsos} class:behind={r.qsos < ly.qsos}>{signed(r.qsos - ly.qsos)} QSOs</span>
      <span class:ahead={r.mults > ly.mults} class:behind={r.mults < ly.mults}>{signed(r.mults - ly.mults)} mults</span>
      <span class:ahead={r.total > ly.score} class:behind={r.total < ly.score}>{signed(r.total - ly.score)} score</span>
      <span class="muted">({ly.qsos.toLocaleString()} QSOs, {ly.mults} mults, {ly.score.toLocaleString()} then)</span>
    </p>
  {/if}

  <h4>Hour by hour</h4>
  <div class="chart">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label="Valid contacts each hour, by band" onpointerleave={() => (hover = null)}>
      {#each r.hours as h, i (h.at)}
        {@const bw = W / r.hours.length}
        {@const x = i * bw}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <g onpointerenter={() => (hover = i)}>
          <rect class="hit" {x} y="0" width={bw} height={H} />
          {#if slowAt.has(h.at)}<rect class="slow" {x} y="0" width={bw} height={H} />{/if}
          {#each r.bands as b, k (b.band)}
            {@const below = r.bands.slice(0, k).reduce((n, o) => n + (h.byBand[o.band] ?? 0), 0)}
            {@const n = h.byBand[b.band] ?? 0}
            {#if n}<rect x={x + 0.5} y={H - ((below + n) / top) * H} width={Math.max(1, bw - 1)} height={(n / top) * H} fill={bandColour[b.band]} />{/if}
          {/each}
        </g>
      {/each}
    </svg>
    <div class="axis"><span>{z(r.start)}</span><span>{top} an hour at the top</span><span>{z(r.end)}</span></div>
    {#if hover != null && r.hours[hover]}
      {@const h = r.hours[hover]}
      <p class="readout">
        <b>{z(h.at)}</b> ({local(h.at)}): {h.qsos} QSOs{#each Object.entries(h.byBand) as [b, n] (b)}, {b} {n}{/each} · {Math.round(h.onMinutes)} min on{slowAt.has(h.at) ? " · slow" : ""}
      </p>
    {:else}
      <p class="readout muted">
        Hover over an hour for its contacts. {#if r.slow.length}Shaded: hours on the air at under 60% of your own rate.{/if}
      </p>
    {/if}
    <p class="legend">
      {#each r.bands as b (b.band)}<span><i style:background={bandColour[b.band]}></i>{b.band}</span>{/each}
    </p>
  </div>

  <h4>
    When bands were open
    <select bind:value={cont} aria-label="Contacts with" title="Contacts with every continent, or one: when each band was open to it">
      <option value="">to everywhere</option>
      {#each r.continents as [c] (c)}<option value={c}>to {CONTINENTS[c] ?? c}</option>{/each}
    </select>
  </h4>
  {#if grid.length}
    <div class="open" style:grid-template-columns="3.5em repeat({r.hours.length}, 1fr)">
      {#each grid as g (g.band)}
        <span class="ob mono">{g.band}</span>
        {#each g.counts as n, i (i)}
          <span
            class="oc"
            style:opacity={n ? 0.18 + 0.82 * (n / gridTop) : 1}
            class:none={!n}
            title="{g.band}, {z(r.start + i * 3_600_000)}: {n} QSO{n === 1 ? '' : 's'}{cont ? ` with ${CONTINENTS[cont] ?? cont}` : ''}"
          ></span>
        {/each}
      {/each}
    </div>
    <div class="axis"><span>{z(r.start)}</span><span>each square an hour; the brighter, the more contacts</span><span>{z(r.end)}</span></div>
  {:else}
    <p class="small muted">No contacts{cont ? ` with ${CONTINENTS[cont] ?? cont}` : ""}.</p>
  {/if}

  <div class="cols">
    <section>
      <h4>By band</h4>
      <table>
        <thead><tr><th>Band</th><th>QSOs</th><th>Points</th><th title="Multipliers first worked on this band">Mults</th><th>Dupes</th><th>Share</th></tr></thead>
        <tbody>
          {#each r.bands as b (b.band)}
            <tr>
              <td><i class="dot" style:background={bandColour[b.band]}></i>{b.band}</td>
              <td>{b.qsos}</td><td>{b.points}</td><td>{b.mults}</td><td>{b.dupes}</td>
              <td>{r.qsos ? Math.round((b.qsos / r.qsos) * 100) : 0}%</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if r.modes.length > 1}<p class="small muted">Modes: {r.modes.map(([m, n]) => `${m} ${n}`).join(", ")}</p>{/if}
    </section>

    <section>
      <h4>Time off</h4>
      {#if r.breaks.length}
        <ul>
          {#each r.breaks.slice(0, 6) as b (b.from)}
            <li>{z(b.from)} to {z(b.to)} <span class="muted">({hm(b.to - b.from)})</span></li>
          {/each}
        </ul>
        {#if r.breaks.length > 6}<p class="small muted">and {r.breaks.length - 6} more.</p>{/if}
      {:else}
        <p class="small muted">No breaks of {view.contest.min_off_minutes ?? 30} minutes or more.</p>
      {/if}
      <h4>Slow hours</h4>
      {#if r.slow.length}
        <p class="small">
          {#each r.slow as h, i (h.at)}{i ? ", " : ""}{z(h.at)} ({h.qsos}){/each}
        </p>
        <p class="small muted">On the air most of the hour, at under 60% of your {Math.round(r.rate)} an hour: tired, a band closing, or a run gone quiet.</p>
      {:else}
        <p class="small muted">None: every hour on the air was near your own rate.</p>
      {/if}
    </section>

    <section>
      <h4>Where</h4>
      {#if r.continents.length}
        <p class="small">{r.continents.map(([c, n]) => `${c} ${n}`).join(" · ")}</p>
      {/if}
      <p class="small">{r.countryCount} countries; most worked:</p>
      <ol>
        {#each r.countries as [c, n] (c)}<li>{c} <span class="muted">{n}</span></li>{/each}
      </ol>
    </section>

    {#if r.operators.length || r.dupeCalls.length || r.invalidWhy.length}
      <section>
        {#if r.operators.length}
          <h4>Operators</h4>
          <ul>
            {#each r.operators as o (o.op)}<li><b>{o.op}</b> {o.qsos} QSOs <span class="muted">({hm(o.on)} on)</span></li>{/each}
          </ul>
        {/if}
        {#if r.dupeCalls.length}
          <h4>Dupes</h4>
          <p class="small">{r.dupeCalls.map(([c, n]) => `${c}${n > 1 ? ` ×${n}` : ""}`).join(", ")}</p>
        {/if}
        {#if r.invalidWhy.length}
          <h4>Not counted</h4>
          <ul>
            {#each r.invalidWhy as [why, n] (why)}<li>{why} <span class="muted">({n})</span></li>{/each}
          </ul>
        {/if}
      </section>
    {/if}
  </div>
  </div>

  {#snippet footer()}
    {#if saved}<span class="saved">{saved}</span>{/if}
    <button onclick={savePage} disabled={saving} title="The report as a web page of its own, charts and all: to keep, attach to an email, or put on a club's site">{saving ? "Saving…" : "Save as a web page…"}</button>
    <button onclick={copy} title="The report as plain text, to paste into a soapbox, a reflector or a club newsletter">{copied ? "Copied" : "Copy as text"}</button>
    <button onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .content {
    display: contents;
  }
  .saved {
    margin-right: auto;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: 6px;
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
    font: 700 1.2rem ui-monospace, Menlo, monospace;
    color: var(--accent);
  }
  .stat.big b {
    font-size: 1.45rem;
  }
  .stat span {
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    text-align: center;
  }
  .vs {
    margin: 8px 0 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    font-weight: 600;
  }
  .ahead {
    color: var(--ok);
  }
  .behind {
    color: var(--bad);
  }
  h4 {
    margin: 12px 0 4px;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .chart svg {
    display: block;
    width: 100%;
    height: 150px;
    background: color-mix(in srgb, var(--panel-2) 70%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .hit {
    fill: transparent;
  }
  .slow {
    fill: color-mix(in srgb, var(--bad) 16%, transparent);
  }
  .axis {
    display: flex;
    justify-content: space-between;
    font: 0.7rem ui-monospace, Menlo, monospace;
    color: var(--muted);
  }
  .readout {
    margin: 2px 0 0;
    font-size: 0.8rem;
    min-height: 1.2em;
  }
  .legend {
    margin: 2px 0 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    font-size: 0.75rem;
  }
  .legend i,
  .dot {
    display: inline-block;
    width: 9px;
    height: 9px;
    border-radius: 2px;
    margin-right: 4px;
    vertical-align: middle;
  }
  .open {
    display: grid;
    gap: 2px;
    align-items: center;
  }
  .ob {
    font-size: 0.75rem;
  }
  .oc {
    height: 14px;
    border-radius: 2px;
    background: var(--accent);
  }
  .oc.none {
    background: color-mix(in srgb, var(--muted) 12%, transparent);
  }
  h4 select {
    margin-left: 8px;
    font-size: 0.75rem;
    text-transform: none;
    letter-spacing: 0;
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 4px 18px;
  }
  table {
    border-collapse: collapse;
    font-size: 0.82rem;
    width: 100%;
  }
  th,
  td {
    text-align: right;
    padding: 2px 6px;
    font-variant-numeric: tabular-nums;
  }
  th:first-child,
  td:first-child {
    text-align: left;
  }
  th {
    color: var(--muted);
    font-weight: 600;
    font-size: 0.72rem;
  }
  ul,
  ol {
    margin: 0;
    padding-left: 18px;
    font-size: 0.82rem;
  }
  ul {
    list-style: none;
    padding-left: 0;
  }
  .small {
    margin: 2px 0;
    font-size: 0.8rem;
  }
</style>
