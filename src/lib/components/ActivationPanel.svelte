<script lang="ts">
  import { onMount } from "svelte";
  import Countdown from "./Countdown.svelte";
  import TwinHint from "./TwinHint.svelte";
  import ActivationSummary from "./ActivationSummary.svelte";
  import ActivationPlan from "./ActivationPlan.svelte";
  import { api, errorText, type LogView } from "$lib/api";
  import { isAusParks, isSiota, isWwbota, isWwff, isZlota, parkRefs, PARK_REF, zlotaNeeded } from "$lib/exchange";
  import { locatorToLatLon } from "$lib/contestinfo";
  import { nextSunTimes } from "$lib/sun";
  import { parkData } from "$lib/parks.svelte";

  /** A park activation's side panel: where you are now, each reference's progress (POTA's on the UTC day toward
   * ten; WWFF's in the whole log toward 10 for VKFF or 44), when the UTC day turns over, the pace, sunrise and
   * sunset at the park, and spotting yourself. Everything but spotting works offline. */
  let {
    view,
    radioKhz = null,
    onpark,
  }: {
    view: LogView;
    /** The radio's frequency, when it's connected: what a spot says. */
    radioKhz?: number | null;
    /** Move to other parks (the references sent from the next contact on). */
    onpark?: (parks: string) => void;
  } = $props();

  // A clock for what changes with time: the last hour, time on air, the UTC day.
  let now = $state(Date.now());
  onMount(() => {
    const id = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(id);
  });

  const iso = (t: number) => new Date(t).toISOString();
  const hhmm = (t: string | number) => iso(new Date(t).getTime()).slice(11, 16);

  let counted = $derived(view.qsos.filter((q) => !q.dupe));
  let today = $derived(iso(now).slice(0, 10));
  let day = $derived.by(() => {
    if (counted.some((q) => q.time.startsWith(today))) return today;
    const last = counted.reduce((d, q) => (q.time.slice(0, 10) > d ? q.time.slice(0, 10) : d), "");
    return last || today;
  });
  let onDay = $derived(counted.filter((q) => q.time.startsWith(day)));
  let mine = $derived(parkRefs(view.setup.sent_number));

  /** AUSParks' ten and SiOTA's three can build up over visits: each such park's or silo's contacts across every log,
   *  looked up again as contacts are logged. */
  let ausTotals = $state<Record<string, number>>({});
  $effect(() => {
    void counted.length;
    for (const p of mine.filter((r) => isAusParks(r) || isSiota(r))) {
      api
        .parkContactsTotal(p)
        .then((n) => (ausTotals = { ...ausTotals, [p]: n }))
        .catch(() => {});
    }
  });

  const HF = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m"];

  /** Each reference: its count toward what it needs, and when a POTA park got there. */
  let parks = $derived.by(() => {
    const refs = new Map<string, { n: number; at: string | null }>(mine.map((p) => [p, { n: 0, at: null }]));
    for (const q of counted) {
      for (const p of parkRefs(q.sent_exch)) {
        const wwff = isWwff(p) || isAusParks(p) || isSiota(p) || isZlota(p) || isWwbota(p);
        if (!wwff && !q.time.startsWith(day)) continue;
        const r = refs.get(p) ?? { n: 0, at: null };
        r.n++;
        if (!wwff && r.n === 10) r.at = q.time;
        refs.set(p, r);
      }
    }
    return [...refs].map(([park, r]) => {
      const aus = isAusParks(park);
      const silo = isSiota(park);
      const wwff = isWwff(park);
      const n = aus || silo ? Math.max(r.n, ausTotals[park] ?? 0) : r.n;
      // SiOTA: three contacts, any band and mode, one of them on HF (160m to 10m).
      const hf = !silo || counted.some((q) => parkRefs(q.sent_exch).includes(park) && HF.includes(q.band));
      const zl = isZlota(park);
      const bunker = isWwbota(park);
      const vhfOnly = bunker && r.n > 0 && !counted.some((q) => parkRefs(q.sent_exch).includes(park) && HF.includes(q.band));
      const needed = silo ? 3 : zl ? zlotaNeeded(park) : bunker ? (vhfOnly ? 5 : 25) : wwff ? (park.startsWith("VKFF-") ? 10 : 44) : 10;
      return { park, ...r, n, wwff: wwff || aus || silo || zl || bunker, aus, silo, zl, bunker, hf, needed };
    });
  });
  let hasPota = $derived(parks.some((p) => !p.wwff));
  /** The references that can be spotted from here: AUSParks takes spots only on its own website. */
  let spottable = $derived(mine.filter((p) => !isAusParks(p)));

  /** The pace: the last hour in twelve five-minute bars, oldest first. */
  let rate = $derived.by(() => {
    const bars = Array<number>(12).fill(0);
    for (const q of counted) {
      const ago = now - new Date(q.time).getTime();
      if (ago >= 0 && ago < 3_600_000) bars[11 - Math.floor(ago / 300_000)]++;
    }
    return bars;
  });
  let lastHour = $derived(rate.reduce((a, b) => a + b, 0));
  let peak = $derived(Math.max(1, ...rate));

  /** On the air today: from the first contact (of the day shown) to the last, or to now if it was recent. */
  let onAir = $derived.by(() => {
    if (!onDay.length) return null;
    const first = new Date(onDay[0].time).getTime();
    const lastAt = new Date(onDay[onDay.length - 1].time).getTime();
    const end = day === today && now - lastAt < 20 * 60_000 ? now : lastAt;
    const mins = Math.max(0, Math.round((end - first) / 60_000));
    return { from: onDay[0].time, text: mins >= 60 ? `${Math.floor(mins / 60)} h ${mins % 60} min` : `${mins} min` };
  });
  const tally = (key: (q: (typeof onDay)[number]) => string) => {
    const m = new Map<string, number>();
    for (const q of onDay) m.set(key(q), (m.get(key(q)) ?? 0) + 1);
    return [...m].sort((a, b) => b[1] - a[1]);
  };
  let byBand = $derived(tally((q) => q.band));
  let byMode = $derived(tally((q) => q.mode));
  let p2p = $derived(onDay.filter((q) => q.rcvd_exch.trim()).length);
  let summary = $state(false);
  let planning = $state(false);
  /** The last five contacts, newest first: who's been worked, at a glance in a pile-up. */
  let recent = $derived(view.qsos.slice(-5).reverse());
  const ago = (t: string) => {
    const m = Math.max(0, Math.round((now - new Date(t).getTime()) / 60_000));
    return m < 1 ? "now" : m < 60 ? `${m}m` : `${Math.floor(m / 60)}h`;
  };

  /** 00:00 UTC next, when POTA's count starts again. */
  let midnight = $derived(new Date(`${today}T00:00:00Z`).getTime() + 86_400_000);
  let midnightSoon = $derived(midnight - now < 2 * 3_600_000);

  // Where the park is, for the sun: the park's own position if it's been looked up, else the log's grid square.
  let place = $state<{ lat: number; lon: number } | null>(null);
  $effect(() => {
    const refs = [...mine];
    void parkData.version;
    const fallback = locatorToLatLon(view.setup.station.locator ?? "");
    api
      .parkLookup(refs)
      .then((infos) => {
        const at = infos.find((i) => i?.latitude != null && i?.longitude != null);
        place = at ? { lat: at.latitude!, lon: at.longitude! } : fallback;
      })
      .catch(() => (place = fallback));
  });
  let sun = $derived(place ? nextSunTimes(place.lat, place.lon, new Date(now)) : null);
  const local = (d: Date) => d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

  // Now at: the parks sent from the next contact on.
  let nowAt = $state("");
  $effect(() => {
    nowAt = view.setup.sent_number;
  });
  let nowAtRefs = $derived(parkRefs(nowAt));
  let nowAtOk = $derived(nowAtRefs.length > 0 && nowAtRefs.every((r) => PARK_REF.test(r)) && nowAtRefs.filter(isWwff).length <= 1);
  let moved = $derived(nowAtRefs.join(", ") !== mine.join(", "));

  // Spotting yourself: POTA parks to POTA, WWFF references to ParksnPeaks. Needs the internet (a phone hotspot).
  let spotting = $state(false);
  let spotFreq = $state("");
  let spotMode = $state("SSB");
  let spotComment = $state("");
  let spotPick = $state<Record<string, boolean>>({});
  let spotSaid = $state<string[]>([]);
  let spotBusy = $state(false);
  let lastSpot = $state<number | null>(null);
  function openSpot() {
    const last = view.qsos.at(-1);
    const khz = radioKhz ?? last?.freq_khz ?? null;
    spotFreq = khz ? khz.toFixed(1) : "";
    spotMode = last?.mode ?? "SSB";
    spotPick = Object.fromEntries(spottable.map((p) => [p, true]));
    spotSaid = [];
    spotting = true;
  }
  async function sendSpot() {
    const freq = Number(spotFreq);
    const refs = spottable.filter((p) => spotPick[p]);
    if (!freq || !refs.length) return;
    spotBusy = true;
    try {
      spotSaid = await api.parkSpot(
        refs.map((reference) => ({ activator: view.setup.station.callsign, reference, freq_khz: freq, mode: spotMode, comment: spotComment.trim() })),
      );
      if (spotSaid.some((s) => !s.startsWith("✗"))) lastSpot = Date.now();
    } catch (e) {
      spotSaid = [errorText(e)];
    } finally {
      spotBusy = false;
    }
  }
  /** Time to spot again: ten quiet minutes since the last contact, and the last spot (if any) that long ago too. */
  let respot = $derived.by(() => {
    const last = view.qsos.at(-1);
    const quiet = !last || now - new Date(last.time).getTime() > 10 * 60_000;
    return quiet && (lastSpot == null || now - lastSpot > 10 * 60_000) && day === today && counted.length > 0;
  });
</script>

<section>
  <div class="head">
    <h3>Park activation</h3>
    <button class="spot" onclick={() => (planning = true)} title="Before you go: what's ready for the field, and an alert to post">Plan</button>
    <button class="spot" onclick={() => (summary = true)} disabled={!counted.length} title="The activation as a picture: the park's map and the numbers, to save and share">Summary</button>
    <button
      class="spot"
      class:nudge={respot}
      onclick={() => (spotting ? (spotting = false) : openSpot())}
      title={respot ? "Quiet for ten minutes: spot yourself again?" : "Spot yourself: POTA parks to POTA, WWFF references to ParksnPeaks (needs the internet)"}
      >{respot ? "Re-spot?" : "Spot me"}</button
    >
  </div>

  {#if spotting}
    <div class="spotform">
      <div class="row">
        <label>kHz <input class="mono" bind:value={spotFreq} inputmode="decimal" /></label>
        <label
          >Mode
          <select bind:value={spotMode}>
            {#each view.contest.modes as m (m)}<option value={m}>{m}</option>{/each}
          </select>
        </label>
      </div>
      <input bind:value={spotComment} placeholder="Comment, e.g. QRT at 0400z" maxlength="60" />
      {#each spottable as p (p)}
        <label class="check"
          ><input type="checkbox" bind:checked={spotPick[p]} />
          {p} to {isWwff(p) || isSiota(p) ? "ParksnPeaks" : isWwbota(p) ? "WWBOTA" : isZlota(p) ? "the DX cluster only, if chosen in Settings (ontheair.nz needs its own sign-in)" : "POTA"}</label
        >
      {/each}
      {#each mine.filter(isAusParks) as p (p)}
        <p class="muted small">{p}: AUSParks takes spots only on its website, ausparks.com/spots.php, once you're logged in.</p>
      {/each}
      <div class="row">
        <button class="primary" onclick={sendSpot} disabled={spotBusy || !Number(spotFreq) || !spottable.some((p) => spotPick[p])}
          >{spotBusy ? "Spotting…" : "Spot"}</button
        >
        <button onclick={() => (spotting = false)}>Close</button>
      </div>
      {#each spotSaid as s, i (i)}<p class="small" class:bad={s.startsWith("✗")}>{s}</p>{/each}
    </div>
  {/if}

  {#if onpark}
    <div class="nowat">
      <label title="The park (or parks) you're at: changing it moves you, and the next contacts are from there"
        >Now at <input class="mono" bind:value={nowAt} spellcheck="false" /></label
      >
      <button disabled={!moved || !nowAtOk} onclick={() => onpark?.(nowAtRefs.join(", "))} title="Log the next contacts from here">Move</button>
    </div>
    <TwinHint value={nowAt} onadd={(r) => (nowAt = [...nowAtRefs, r].join(", "))} />
  {/if}

  {#if recent.length}
    <div class="recent" title="The last contacts: to check a call that comes back">
      {#each recent as q (q.id)}
        <span class="mono"><b>{q.call}</b> <span class="muted">{q.band} {q.mode} {ago(q.time)}</span></span>
      {/each}
    </div>
  {/if}

  {#if hasPota}
    <p class="muted">
      POTA: {day === today ? "today" : day} (UTC){#if day === today}
        · <span class:warn={midnightSoon}>new UTC day <Countdown at={iso(midnight)} mode="until" /></span>{/if}
    </p>
  {/if}
  {#each parks as p (p.park)}
    <div
      class="park"
      title={p.silo
        ? `${p.n} of the ${p.needed} contacts ${p.park} needs, one of them on HF, from every visit in your logs (SiOTA counts them over any number of activations)`
        : p.aus
        ? `${p.n} of the ${p.needed} contacts ${p.park} needs, from every visit in your logs (AUSParks counts them over any number of visits)`
        : p.zl
        ? `${p.n} of the ${p.needed} contact${p.needed === 1 ? "" : "s"} ${p.park} needs for ZLOTA, in this log`
        : p.bunker
        ? `${p.n} of the ${p.needed} contacts ${p.park} needs for WWBOTA (25 on HF, or 5 all on VHF), in this log`
        : p.wwff
        ? `${p.n} of the ${p.needed} contacts ${p.park} needs, in this log (WWFF counts them over any number of activations)`
        : `${p.n} of the ${p.needed} contacts a UTC day needs for a valid POTA activation of ${p.park}`}
    >
      <span class="mono">{p.park}</span>
      <span class="parkbar"><span class:done={p.n >= p.needed && p.hf} style:width="{Math.min(100, (p.n / p.needed) * 100)}%"></span></span>
      <b class:ok={p.n >= p.needed && p.hf}>{p.n}</b>
    </div>
    <p class="muted small">
      {#if p.n >= p.needed && p.hf}✓ Activated{p.at ? ` at ${hhmm(p.at)} UTC` : ""}{:else if p.n >= p.needed}One on HF still to make (160m to 10m){:else}{p.needed - p.n} more for {p.wwff ? `the ${p.needed}` : "a valid activation"}{/if}{p.silo
        ? ` · SiOTA, every visit${p.hf ? "" : ", one on HF"}`
        : p.aus
        ? " · AUSParks, every visit"
        : p.zl
          ? " · ZLOTA, this log"
          : p.bunker
            ? " · WWBOTA, this log"
            : p.wwff
              ? " · WWFF, this log"
              : ""}
    </p>
  {:else}
    <p class="muted">Set your park in the log setup.</p>
  {/each}

  {#if counted.length}
    <div class="rate" title="Contacts in each five minutes of the last hour">
      {#each rate as n, i (i)}<span style:height="{(n / peak) * 100}%" class:some={n > 0}></span>{/each}
    </div>
    <p class="muted small">
      {lastHour} in the last hour{#if p2p} · {p2p} park-to-park{/if}{#if onAir} · on air {onAir.text} (from {hhmm(onAir.from)} UTC){/if}
    </p>
    {#if byBand.length}
      <p class="muted small">{byBand.map(([b, n]) => `${b} ${n}`).join(" · ")} — {byMode.map(([m, n]) => `${m} ${n}`).join(" · ")}</p>
    {/if}
  {/if}

  {#if sun}
    <p class="muted small" title="At the park ({place?.lat.toFixed(2)}, {place?.lon.toFixed(2)}), in this computer's time">
      {#if sun.up}☀ Sunset {sun.set ? local(sun.set) : "—"}{#if sun.rise} · sunrise {local(sun.rise)}{/if}{:else}☾ Sunrise {sun.rise
          ? local(sun.rise)
          : "—"}{#if sun.set} · sunset {local(sun.set)}{/if}{/if}
    </p>
  {/if}
  {#if summary}<ActivationSummary {view} {day} onclose={() => (summary = false)} />{/if}
  {#if planning}<ActivationPlan {view} onclose={() => (planning = false)} />{/if}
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
    gap: 3px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .head h3 {
    margin-right: auto;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent);
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 0.78rem;
  }
  .muted {
    color: var(--muted);
  }
  .warn {
    color: var(--warn);
    font-weight: 700;
  }
  .bad {
    color: var(--bad);
  }
  .ok {
    color: var(--ok);
  }
  .spot {
    font-size: 0.72rem;
    padding: 1px 8px;
  }
  .spot.nudge {
    border-color: var(--warn);
    color: var(--warn);
  }
  .spotform {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px;
    margin: 4px 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-2);
    font-size: 0.8rem;
  }
  .spotform .row {
    display: flex;
    gap: 6px;
    align-items: end;
  }
  .spotform label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .spotform label.check {
    flex-direction: row;
    align-items: center;
    gap: 5px;
  }
  .spotform input:not([type="checkbox"]) {
    min-width: 0;
    width: 100%;
  }
  .recent {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 4px 0;
    padding: 4px 6px;
    border-radius: var(--radius);
    background: var(--panel-2);
    font-size: 0.8rem;
  }
  .nowat {
    display: flex;
    align-items: end;
    gap: 6px;
    margin: 4px 0;
  }
  .nowat label {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.72rem;
    color: var(--muted);
  }
  .nowat input {
    width: 100%;
    min-width: 0;
  }
  .nowat button {
    font-size: 0.75rem;
  }
  .park {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .parkbar {
    height: 8px;
    border-radius: 4px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    overflow: hidden;
  }
  .parkbar span {
    display: block;
    height: 100%;
    background: var(--warn);
  }
  .parkbar span.done {
    background: var(--ok);
  }
  /* The last hour, five minutes a bar. */
  .rate {
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    align-items: end;
    gap: 2px;
    height: 28px;
    margin-top: 8px;
    border-bottom: 1px solid var(--border);
  }
  .rate span {
    display: block;
    min-height: 1px;
    background: color-mix(in srgb, var(--accent) 35%, transparent);
    border-radius: 2px 2px 0 0;
  }
  .rate span.some {
    background: var(--accent);
  }
</style>
