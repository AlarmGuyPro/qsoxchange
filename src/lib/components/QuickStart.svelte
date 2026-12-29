<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api, errorText, isLocator, type ContestDef, type LogSetup, type ParkInfo, type SummitInfo } from "$lib/api";
  import { isWwff, parkProgram, parkRefs, programName, sentNumberProblem, summitRef } from "$lib/exchange";
  import { fromParks, locate, type Located } from "$lib/location";
  import { isMobile } from "$lib/platform";
  import PlaceMap from "./PlaceMap.svelte";
  import { SOTA_DATA_ALLOWED } from "$lib/sota";

  /** Starting an activation in the field, on one screen: park or summit, your call, where you are (the GPS, or the
   * park's listed position), and the nearest parks to choose from (with the same park in the other programs, for a
   * two-fer or three-fer). The rest of a log's setup is what the desktop's new log would have, and can be changed
   * later in Settings. */
  let {
    contests,
    callsign = "",
    makeSetup,
    onstart,
    onother,
    onsettings,
    oncancel,
  }: {
    contests: ContestDef[];
    /** Your call from the settings, to start from. */
    callsign?: string;
    /** A new log's setup for a contest, as the desktop's New log starts it. */
    makeSetup: (contest: ContestDef) => LogSetup;
    /** Make the log and open it. */
    onstart: (setup: LogSetup, name: string) => Promise<void>;
    /** Any other log: open one, a contest, everyday logging. */
    onother: () => void;
    /** Settings, with no log needed: a new phone is paired with the main logger there. */
    onsettings?: () => void;
    /** Back to the log that's open, if there is one. */
    oncancel?: () => void;
  } = $props();

  type Kind = "pota" | "sota";
  type Recent = { kind: Kind; ref: string; name: string };
  const RECENT_KEY = "qsoxchange.field.recent";
  function loadRecent(): Recent[] {
    try {
      const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
      return Array.isArray(v) ? v.filter((r) => r && (r.kind === "pota" || r.kind === "sota") && typeof r.ref === "string") : [];
    } catch {
      return [];
    }
  }
  const recent = loadRecent();

  let kind = $state<Kind>(recent[0]?.kind ?? "pota");
  let call = $state(untrack(() => callsign.toUpperCase()));
  // A call entered in Settings from here, while the box is still empty.
  $effect(() => {
    const c = callsign.toUpperCase();
    if (c && !untrack(() => call.trim())) call = c;
  });
  let refText = $state("");
  let grid = $state("");
  /** A grid typed by hand: kept, whatever park is chosen. */
  let gridTyped = $state(false);
  /** Where the grid came from, when it's the park's rather than the GPS's. */
  let gridFrom = $state("");
  let located = $state<Located | null>(null);
  let locating = $state(false);
  let near = $state<(ParkInfo & { km: number })[]>([]);
  /** The summits near you, from SOTA's list (fetched the first time Summit is chosen). */
  let summitsNear = $state<(SummitInfo & { km: number })[]>([]);
  let summitNote = $state("");
  let summitPicked = $state<SummitInfo | null>(null);
  /** A place near you shown on a map, before (or instead of) choosing it. */
  type Shown = { latitude: number; longitude: number; title: string; detail: string; refs: string[]; kind: Kind };
  let mapFor = $state<Shown | null>(null);
  function showPark(p: { name: string; km: number; refs: string[] }) {
    const info = near.find((n) => p.refs.includes(n.reference) && n.latitude != null && n.longitude != null);
    if (!info) return;
    mapFor = {
      latitude: info.latitude!,
      longitude: info.longitude!,
      title: p.name,
      detail: [p.refs.join(" · "), info.kind, info.location].filter(Boolean).join(" · "),
      refs: p.refs,
      kind: "pota",
    };
  }
  function showSummit(m: SummitInfo) {
    mapFor = {
      latitude: m.latitude,
      longitude: m.longitude,
      title: m.name,
      detail: `${m.reference} · ${m.altitude_m} m · ${m.points} points · ${m.region}`,
      refs: [m.reference],
      kind: "sota",
    };
  }
  function chooseShown() {
    if (!mapFor) return;
    if (mapFor.kind === "sota") refText = mapFor.refs[0];
    else {
      const place = places.find((p) => p.refs.join() === mapFor!.refs.join());
      if (place && !placeOn(place)) choosePlace(place);
    }
    mapFor = null;
  }
  let names = $state<Record<string, string>>({});
  let twins = $state<ParkInfo[]>([]);
  let note = $state("");
  let error = $state("");
  let busy = $state(false);

  const contest = $derived(contests.find((c) => c.id === kind));
  const refs = $derived(kind === "pota" ? parkRefs(refText).filter(Boolean) : []);
  const summit = $derived(kind === "sota" ? summitRef(refText) : null);
  const sent = $derived(kind === "pota" ? refs.join(", ") : (summit ?? refText.trim().toUpperCase()));

  /** Where you are: the device's GPS first, then a GPS plugged in, the last known position. */
  async function findMe() {
    locating = true;
    try {
      located = await locate();
      if (located) {
        grid = located.locator;
        near = await api.parksNear(located.latitude, located.longitude).catch(() => []);
        for (const p of near) names[p.reference] = p.name;
        if (SOTA_DATA_ALLOWED) summitsNear = await api.summitsNear(located.latitude, located.longitude).catch(() => []);
        // Nothing typed yet: the nearest park, if you're in it (or nearly).
        if (kind === "pota" && !refText.trim() && places[0] && places[0].km <= 2) choosePlace(places[0]);
      }
    } finally {
      locating = false;
    }
  }

  onMount(() => {
    // Naming parks and finding the nearest needs POTA's list, kept once (about 12 MB): fetched now if it isn't.
    api
      .potaListStatus()
      .then(async (s) => {
        // The park lists, once (and again for the silos, which an older copy didn't fetch).
        if (s.count > 0 && s.silos > 0) return;
        note = s.count > 0 ? "Getting SiOTA's silos, to find the silos near you…" : "Getting the park and silo lists (once, about 12 MB) to find the parks near you…";
        await api.potaListDownload();
        note = "";
        if (located) near = await api.parksNear(located.latitude, located.longitude).catch(() => []);
      })
      .catch(() => (note = "The park and silo lists couldn't be downloaded: type your park, and it's checked when there's internet."));
    findMe();
  });

  /** The parks near you by place: one park is often in POTA, WWFF and AUSParks under one name, and choosing it
   * takes all of its references (a three-fer in one tap). Closest first. */
  const places = $derived.by(() => {
    const by = new Map<string, { name: string; km: number; refs: string[] }>();
    for (const p of near) {
      const key = p.name.trim().toLowerCase() || p.reference;
      const place = by.get(key);
      if (place && Math.abs(place.km - p.km) < 5) place.refs.push(p.reference);
      else if (!place) by.set(key, { name: p.name, km: p.km, refs: [p.reference] });
    }
    // POTA first, then WWFF, then AUSParks: the order they're sent in and spotted to.
    const order = (r: string) => ["POTA", "WWFF", "AUSPARKS", "SIOTA"].indexOf(parkProgram(r));
    for (const place of by.values()) place.refs.sort((a, b) => order(a) - order(b));
    return [...by.values()].sort((a, b) => a.km - b.km);
  });
  const placeOn = (p: { refs: string[] }) => p.refs.every((r) => refs.includes(r));
  function choosePlace(p: { refs: string[] }) {
    const now = parkRefs(refText).filter(Boolean);
    if (placeOn(p)) {
      refText = now.filter((r) => !p.refs.includes(r)).join(", ");
      return;
    }
    // One WWFF reference at a time: the place's takes the place of one chosen before.
    const wwff = p.refs.some(isWwff);
    refText = [...now.filter((r) => !p.refs.includes(r) && !(wwff && isWwff(r))), ...p.refs].join(", ");
  }

  /** A park chosen or let go. WWFF activates one reference at a time, so a second one takes the first's place. */
  function toggle(ref: string) {
    const now = parkRefs(refText).filter(Boolean);
    let next = now.includes(ref) ? now.filter((r) => r !== ref) : [...now.filter((r) => !(isWwff(r) && isWwff(ref))), ref];
    refText = next.join(", ");
  }

  /** SOTA's summit list, fetched the first time Summit is chosen (about 25 MB), then the summits near you. */
  let summitsAsked = false;
  $effect(() => {
    if (!SOTA_DATA_ALLOWED || kind !== "sota" || summitsAsked) return;
    summitsAsked = true;
    api
      .summitsStatus()
      .then(async (st) => {
        if (st.count === 0) {
          summitNote = "Getting SOTA's summit list (once, about 25 MB) to find the summits near you…";
          await api.summitsDownload();
          summitNote = "";
        }
        const fix = untrack(() => located);
        if (fix) summitsNear = await api.summitsNear(fix.latitude, fix.longitude).catch(() => []);
      })
      .catch(() => (summitNote = "SOTA's summit list couldn't be downloaded: type your summit, it's checked when there's internet."));
  });

  /** A summit typed or chosen: its name and height from the list, and the grid from it (as for a park, unless the GPS
   * has you on it, within the activation zone's few hundred metres, or a grid was typed). */
  $effect(() => {
    const ref = summit;
    if (!ref || !SOTA_DATA_ALLOWED) {
      summitPicked = null;
      return;
    }
    let current = true;
    api
      .summitLookup(ref)
      .then(async (info) => {
        if (!current) return;
        summitPicked = info;
        if (!info || untrack(() => gridTyped)) return;
        const fix = untrack(() => located);
        const here = untrack(() => summitsNear.find((s) => s.reference === ref));
        if (fix?.source === "device" && here && here.km < 0.3) {
          grid = fix.locator;
          gridFrom = "";
          return;
        }
        const g = await api.locatorOf(info.latitude, info.longitude).catch(() => null);
        if (current && g && !gridTyped) {
          grid = g;
          gridFrom = `From ${ref}'s summit, in SOTA's list.`;
        }
      })
      .catch(() => {});
    return () => (current = false);
  });

  /** The grid follows the park chosen: its listed position's grid, unless the GPS puts you in the park already (its
   * fix is more exact than the park's middle) or a grid was typed. Away from the park (a GPS fix at home, or none),
   * the GPS's grid would be home's. */
  $effect(() => {
    const first = refs[0];
    if (!first || untrack(() => gridTyped)) return;
    const here = untrack(() => near.find((n) => n.reference === first) ?? near.find((n) => refs.includes(n.reference)));
    const fix = untrack(() => located);
    if (here && fix?.source === "device" && here.km < 1) {
      grid = fix.locator;
      gridFrom = "";
      return;
    }
    let current = true;
    (async () => {
      const info = here ?? (await api.parkLookup([first]).catch(() => []))[0] ?? null;
      let g = info?.grid && isLocator(info.grid) ? info.grid : "";
      if (!g && info?.latitude != null && info.longitude != null) g = (await api.locatorOf(info.latitude, info.longitude).catch(() => null)) ?? "";
      if (!g) g = (await fromParks(refs).catch(() => null))?.locator ?? "";
      if (current && g && !gridTyped) {
        grid = g;
        gridFrom = `From ${info?.reference ?? first}'s listed position: check it, you may be some way from it.`;
      }
    })();
    return () => (current = false);
  });

  // The same park in the other programs (POTA, VKFF, AUSParks): offered for a two-fer or three-fer.
  $effect(() => {
    const chosen = refs;
    if (!chosen.length) {
      twins = [];
      return;
    }
    let current = true;
    Promise.all(chosen.map((r) => api.parkTwins(r).catch(() => [] as ParkInfo[]))).then((all) => {
      if (!current) return;
      const seen = new Set(chosen);
      twins = all.flat().filter((t) => !seen.has(t.reference) && (seen.add(t.reference), true));
      for (const t of twins) names[t.reference] = t.name;
    });
    api
      .parkLookup(chosen)
      .then((infos) => infos.forEach((i, n) => i && current && (names[chosen[n]] = i.name)))
      .catch(() => {});
    return () => (current = false);
  });

  let refBox = $state<HTMLInputElement>();
  let callBox = $state<HTMLInputElement>();
  let gridBox = $state<HTMLInputElement>();
  /** What's missing, said beside Start, with its box brought into view. */
  function missing(what: string, box?: HTMLInputElement) {
    error = what;
    box?.scrollIntoView({ block: "center" });
    box?.focus({ preventScroll: true });
  }

  async function start() {
    error = "";
    if (!contest) return (error = "This version has no park or summit log type.");
    if (kind === "pota" && !sent) return missing("Choose the park you're at, or type it.", refBox);
    if (kind === "sota" && !summit) return missing("Enter the summit you're activating, like VK2/HU-001.", refBox);
    if (!call.trim()) return missing("Enter your callsign.", callBox);
    const problem = sentNumberProblem(contest, sent);
    if (problem) return missing(problem, refBox);
    busy = true; // Looking the park up can take a while on a weak signal.
    try {
      // No GPS fix: the park's listed position, near enough to start with (it can be corrected in Settings).
      let locator = grid.trim();
      if (!isLocator(locator) && kind === "pota") {
        const fromPark = await fromParks(refs);
        if (fromPark) locator = fromPark.locator;
      }
      if (!isLocator(locator) || locator.length < 4) return missing("Enter your grid locator (or press Find me), like QF56od.", gridBox);
      const setup = makeSetup(contest);
      setup.start = new Date().toISOString();
      setup.station = { ...setup.station, callsign: call.trim().toUpperCase(), locator };
      setup.sent_number = sent;
      const refsForName = kind === "pota" ? refs : [sent];
      const kept: Recent[] = refsForName.map((r) => ({ kind, ref: r, name: names[r] ?? "" }));
      try {
        const rest = loadRecent().filter((r) => !kept.some((k) => k.ref === r.ref));
        localStorage.setItem(RECENT_KEY, JSON.stringify([...kept, ...rest].slice(0, 8)));
      } catch {
        // Not kept: only the recent list is lost.
      }
      await onstart(setup, `${sent} ${setup.start.slice(0, 10)}`);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const recentOfKind = $derived(recent.filter((r) => r.kind === kind));
  const upper = (e: Event & { currentTarget: HTMLInputElement }) => e.currentTarget.value.toUpperCase();
</script>

<div class="quick" class:mobile={isMobile}>
  <header>
    {#if oncancel}<button class="icon" onclick={oncancel} aria-label="Back to the log">‹</button>{/if}
    <h1>Start an activation</h1>
    {#if onsettings}<button class="icon settings" onclick={onsettings} aria-label="Settings" title="Settings">⚙</button>{/if}
  </header>

  <div class="body">
    <div class="seg" role="radiogroup" aria-label="What you're activating">
      <button role="radio" aria-checked={kind === "pota"} class:on={kind === "pota"} onclick={() => ((kind = "pota"), (refText = ""))}>Park</button>
      <button role="radio" aria-checked={kind === "sota"} class:on={kind === "sota"} onclick={() => ((kind = "sota"), (refText = ""))}>Summit</button>
    </div>

    <!-- First, above the park box: choosing a park adds to what's below it, so the list never moves under a thumb. -->
    {#if kind === "pota"}
      <section>
        <h2>
          Parks near you
          <button class="small" onclick={findMe} disabled={locating}>{locating ? "Finding you…" : "Find me"}</button>
        </h2>
        {#if note}<p class="muted">{note}</p>{/if}
        {#if near.length}
          <ul class="list">
            {#each places.slice(0, 8) as p (p.refs.join())}
              <li>
                <button class:on={placeOn(p)} onclick={() => choosePlace(p)}>
                  <span class="place">
                    <span class="name">{p.name}</span>
                    <span class="mono refs">{p.refs.join(" · ")}</span>
                  </span>
                  <span class="km muted">{p.km < 1 ? "here" : `${Math.round(p.km)} km`}</span>
                </button>
                <button class="mapbtn" onclick={() => showPark(p)} aria-label="{p.name} on a map" title="On a map">🗺</button>
              </li>
            {/each}
          </ul>
        {:else if !locating}
          <p class="muted">{located ? "No parks in the lists near here." : "Location isn't on, or there's no fix yet: type your park, or press Find me."}</p>
        {/if}
      </section>
    {/if}

    {#if kind === "sota" && SOTA_DATA_ALLOWED}
      <section>
        <h2>
          Summits near you
          <button class="small" onclick={findMe} disabled={locating}>{locating ? "Finding you…" : "Find me"}</button>
        </h2>
        {#if summitNote}<p class="muted">{summitNote}</p>{/if}
        {#if summitsNear.length}
          <ul class="list">
            {#each summitsNear.slice(0, 8) as m (m.reference)}
              <li>
                <button class:on={summit === m.reference} onclick={() => (refText = m.reference)}>
                  <span class="place">
                    <span class="name">{m.name}</span>
                    <span class="mono refs">{m.reference} · {m.altitude_m} m · {m.points} pt{m.points === 1 ? "" : "s"}</span>
                  </span>
                  <span class="km muted">{m.km < 0.3 ? "here" : m.km < 10 ? `${m.km.toFixed(1)} km` : `${Math.round(m.km)} km`}</span>
                </button>
                <button class="mapbtn" onclick={() => showSummit(m)} aria-label="{m.name} on a map" title="On a map">🗺</button>
              </li>
            {/each}
          </ul>
        {:else if !locating && !summitNote}
          <p class="muted">{located ? "No summits within 30 km of here." : "Location isn't on, or there's no fix yet: type your summit, or press Find me."}</p>
        {/if}
      </section>
    {/if}

    <label>
      <span>{kind === "pota" ? "Your park or silo (or several)" : "Your summit"}</span>
      <input
        class="mono big"
        bind:this={refBox}
        bind:value={refText}
        oninput={(e) => (refText = upper(e))}
        autocapitalize="characters"
        autocomplete="off"
        spellcheck="false"
        placeholder={kind === "pota" ? "AU-1961, VKFF-0195, VK-YND2" : "VK2/HU-001"}
      />
    </label>
    {#if kind === "sota" && summitPicked}
      <p class="muted small-note">{summitPicked.name} · {summitPicked.altitude_m} m · {summitPicked.points} points · {summitPicked.region}</p>
    {/if}
    {#if kind === "pota" && refs.length}
      <ul class="chosen">
        {#each refs as r (r)}
          <li>
            <span class="badge">{programName(parkProgram(r)).split(" ")[0]}</span><b class="mono">{r}</b>
            <span class="muted">{names[r] ?? ""}</span>
            <button class="x" onclick={() => toggle(r)} aria-label="Take {r} off">×</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if twins.length}
      <div class="twins">
        <span class="muted">{refs.length === 1 ? "Two-fer?" : "Three-fer?"}</span>
        {#each twins as t (t.reference)}
          <button class="add" onclick={() => toggle(t.reference)}>+ <b class="mono">{t.reference}</b> {t.name}</button>
        {/each}
      </div>
    {/if}


    {#if recentOfKind.length}
      <section>
        <h2>Recent</h2>
        <div class="chips">
          {#each recentOfKind as r (r.ref)}
            <button class:on={kind === "pota" ? refs.includes(r.ref) : summit === r.ref} onclick={() => (kind === "pota" ? toggle(r.ref) : (refText = r.ref))}>
              <b class="mono">{r.ref}</b>{#if r.name}<span> {r.name}</span>{/if}
            </button>
          {/each}
        </div>
      </section>
    {/if}

    <div class="row">
      <label class="grow">
        <span>Your call</span>
        <input class="mono" bind:this={callBox} value={call} oninput={(e) => (call = upper(e))} autocapitalize="characters" autocomplete="off" spellcheck="false" placeholder="VK2ABC" />
      </label>
      <label class="grow">
        <span>Grid</span>
        <input
          class="mono"
          bind:this={gridBox}
          bind:value={grid}
          oninput={() => ((gridTyped = true), (gridFrom = ""))}
          autocomplete="off"
          spellcheck="false"
          placeholder={kind === "pota" ? "From the park" : "QF56od"}
        />
      </label>
    </div>
    {#if gridFrom}<p class="warn small-note">{gridFrom}</p>{:else if located}<p class="muted small-note">{located.label}</p>{/if}
  </div>

  <footer>
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    <button class="go" onclick={start} disabled={busy}>{busy ? "Starting…" : `Start${sent ? ` at ${sent}` : ""}`}</button>
    <button class="ghost" onclick={onother}>Another kind of log, or open one…</button>
  </footer>
  {#if mapFor}
    <div class="sheet" role="dialog" aria-modal="true" aria-label={mapFor.title}>
      <header>
        <button class="icon" onclick={() => (mapFor = null)} aria-label="Back">‹</button>
        <h1>{mapFor.title}</h1>
      </header>
      <div class="body">
        <p class="muted">{mapFor.detail}</p>
        <PlaceMap
          latitude={mapFor.latitude}
          longitude={mapFor.longitude}
          label={mapFor.title}
          me={located ? { latitude: located.latitude, longitude: located.longitude } : null}
        />
      </div>
      <footer>
        <button class="go" onclick={chooseShown}>Choose {mapFor.refs.join(", ")}</button>
        <button class="ghost" onclick={() => (mapFor = null)}>Back to the list</button>
      </footer>
    </div>
  {/if}
</div>

<style>
  .quick {
    position: fixed;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--fg);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left);
  }
  .quick.mobile {
    padding-top: max(env(safe-area-inset-top), 28px);
  }
  .mono {
    font-family: ui-monospace, "SF Mono", "Roboto Mono", Menlo, monospace;
  }
  .muted {
    color: var(--muted);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    background: var(--panel);
    border-bottom: 2px solid var(--accent);
  }
  h1 {
    margin: 0;
    font-size: 1.2rem;
    color: var(--accent);
  }
  .icon {
    min-width: 44px;
    min-height: 44px;
    font-size: 1.8rem;
    background: transparent;
    box-shadow: none;
    border: none;
    color: var(--fg);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px;
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
    box-sizing: border-box;
  }
  .seg {
    display: flex;
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
  }
  .seg button {
    flex: 1;
    min-height: 48px;
    background: var(--panel);
    border: none;
    color: var(--muted);
    font-size: 1rem;
    font-weight: 700;
  }
  .seg button.on {
    background: var(--primary);
    color: var(--primary-fg);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.75rem;
    color: var(--label);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    min-width: 0;
  }
  label input {
    font-size: 1.1rem;
    padding: 10px;
    min-height: 48px;
    width: 100%;
    box-sizing: border-box;
    border-radius: 8px;
    text-transform: none;
    letter-spacing: normal;
  }
  input.big {
    font-size: 1.5rem;
    font-weight: 700;
  }
  .row {
    display: flex;
    gap: 10px;
  }
  .grow {
    flex: 1;
  }
  h2 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 0 8px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .small {
    min-height: 36px;
    padding: 0 12px;
    border-radius: 6px;
    text-transform: none;
    letter-spacing: normal;
  }
  .chosen {
    list-style: none;
    margin: -4px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .badge {
    display: inline-block;
    font-size: 0.7rem;
    padding: 1px 6px;
    margin-right: 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--muted);
  }
  .twins {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .add {
    min-height: 44px;
    padding: 0 12px;
    border-radius: 8px;
    background: transparent;
    border: 1px solid var(--ok);
    color: var(--ok);
    text-align: left;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
  }
  .list li + li {
    border-top: 1px solid var(--border);
  }
  .list button {
    display: flex;
    align-items: baseline;
    gap: 10px;
    width: 100%;
    min-height: 52px;
    padding: 10px 12px;
    background: var(--panel);
    border: none;
    color: var(--fg);
    text-align: left;
    font-size: 1rem;
  }
  .list li {
    display: flex;
  }
  .list li > button:first-child {
    flex: 1;
    min-width: 0;
  }
  .list .mapbtn {
    flex: none;
    width: 52px;
    min-height: 52px;
    padding: 0;
    justify-content: center;
    border-left: 1px solid var(--border);
    font-size: 1.2rem;
  }
  .sheet {
    position: fixed;
    inset: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    padding: inherit;
  }
  .list button.on {
    background: var(--highlight);
    box-shadow: inset 4px 0 0 var(--accent);
  }
  .place {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .refs {
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--accent);
  }
  .chosen li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .chosen b {
    white-space: nowrap;
  }
  .x {
    margin-left: auto;
    min-width: 40px;
    min-height: 40px;
    background: transparent;
    border: none;
    color: var(--muted);
    font-size: 1.3rem;
  }
  .km {
    flex: none;
    font-size: 0.85rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chips button {
    min-height: 44px;
    padding: 0 14px;
    border-radius: 22px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
  }
  .chips button.on {
    border-color: var(--accent);
    background: var(--highlight);
  }
  .small-note {
    margin: -8px 0 0;
    font-size: 0.85rem;
  }
  .warn {
    color: var(--warn);
  }
  .settings {
    margin-left: auto;
    font-size: 1.4rem;
  }
  .bad {
    text-align: center;
    color: var(--bad);
    font-weight: 600;
    margin: 0;
  }
  footer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px max(env(safe-area-inset-bottom), 16px);
    background: var(--panel);
    border-top: 1px solid var(--border);
  }
  .go {
    min-height: 56px;
    font-size: 1.15rem;
    font-weight: 800;
    background: var(--primary);
    border: 1px solid var(--primary-border);
    color: var(--primary-fg);
    border-radius: 10px;
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
  }
  .go:disabled {
    opacity: 0.45;
  }
  .ghost {
    min-height: 44px;
    background: transparent;
    box-shadow: none;
    border: none;
    color: var(--muted);
    text-decoration: underline;
  }
</style>
