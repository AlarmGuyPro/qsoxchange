<script lang="ts">
  import { untrack } from "svelte";
  import CodeSuggest from "./CodeSuggest.svelte";
  import TwinHint from "./TwinHint.svelte";
  import ParkCard from "./ParkCard.svelte";
  import NearbyMap from "./NearbyMap.svelte";
  import { locate, fromParks, denied as locationDenied } from "$lib/location";
  import { parkRefs, sentHint, sentNumberProblem, summitRef } from "$lib/exchange";
  import { api, type ParkInfo } from "$lib/api";
  import { calendar, nextRun } from "$lib/schedule";
  import { codeMatches, isLocator, isRover, numberMeaning, pad, type Bonus, type ContestDef, type LogSetup } from "$lib/api";

  let {
    contests,
    initial,
    isNew,
  }: {
    contests: ContestDef[];
    initial: LogSetup;
    isNew: boolean;
  } = $props();

  let setup = $state<LogSetup>(untrack(() => $state.snapshot(initial)) as LogSetup);
  const startDate0 = new Date(setup.start);
  let startDate = $state(
    `${startDate0.getUTCFullYear()}-${pad(startDate0.getUTCMonth() + 1)}-${pad(startDate0.getUTCDate())}`,
  );
  let startTime = $state(`${pad(startDate0.getUTCHours())}:${pad(startDate0.getUTCMinutes())}`);
  let error = $state("");

  let contest = $derived(contests.find((c) => c.id === setup.contest_id));
  let general = $derived(!!contest?.general);
  let generic = $derived(!!contest?.generic);
  // General logging first, then a generic contest, then the named contests.
  /** The regions the contests come from, in a set order, then any others. */
  const REGION_ORDER = ["Worldwide", "Australia & Oceania", "North America", "Asia", "Europe"];
  let regions = $derived.by(() => {
    const present = [...new Set(contests.map((c) => c.region).filter(Boolean))];
    return [...REGION_ORDER.filter((r) => present.includes(r)), ...present.filter((r) => !REGION_ORDER.includes(r)).sort()];
  });
  let choices = $derived(
    [...contests].sort((a, b) => Number(b.general) - Number(a.general) || Number(b.generic) - Number(a.generic)),
  );
  /** The Log type list: in a new log, the named contests only (the general log types come from the Type of log
   * chosen, and the generic contest isn't offered); an existing log shows its own. */
  let logTypes = $derived(isNew ? choices.filter((c) => !c.general && !c.generic) : choices);
  /** In a new log, the contests on now and in the next week, at the top of the list: each once. */
  let current = $derived.by(() => {
    if (!isNew) return { on: [], soon: [] };
    const cal = calendar(logTypes, new Date(), 7);
    const once = (rs: typeof cal.on) => rs.filter((r, i) => rs.findIndex((x) => x.contest.id === r.contest.id) === i).map((r) => r.contest);
    const on = once(cal.on);
    return { on, soon: once(cal.soon).filter((c) => !on.includes(c)) };
  });
  let bandBonuses = $derived(contest?.scoring.bonus.filter((b) => b.per_band) ?? []);
  /** What the code you send stands for, in contests with a code list (e.g. your VK shire). */
  let sentSuggest = $state<CodeSuggest>();
  let sentFocused = $state(false);
  let sentMeaning = $derived(
    contest && setup.sent_number.trim() ? numberMeaning(contest, setup.sent_number) : null,
  );

  /** Bands ticked for a per-band bonus. Without a list (older logs) the category claims every band. */
  function bonusBands(b: Bonus): string[] {
    return setup.bonus_bands[b.category] ?? (setup.categories[b.category] === b.value ? (contest?.bands ?? []) : []);
  }

  function toggleBonusBand(b: Bonus, band: string, on: boolean) {
    const bands = bonusBands(b).filter((x) => x !== band);
    setup.bonus_bands[b.category] = on ? [...bands, band] : bands;
  }

  /** The local-time points rule, if this contest has one (only RD at present). The offset is used for nothing else. */
  let localTime = $derived(contest?.scoring.points.local_time ?? null);

  /** Where each offset is used, for the VK/ZL region. Daylight-saving offsets are listed separately. */
  const places: Record<number, string> = {
    0: "UTC",
    480: "WA (AWST)",
    525: "Eucla",
    570: "SA, NT (ACST)",
    600: "QLD, NSW, VIC, TAS, ACT (AEST)",
    630: "SA (ACDT), Lord Howe Is.",
    660: "NSW, VIC, TAS, ACT (AEDT), Lord Howe Is. (summer)",
    690: "Norfolk Is.",
    720: "New Zealand (NZST), Norfolk Is. (summer)",
    765: "Chatham Is.",
    780: "New Zealand (NZDT)",
    825: "Chatham Is. (summer)",
  };
  // Half-hour steps from UTC-12 to UTC+14, plus the region's 45-minute zones and the log's own value.
  let offsets = $derived(
    [
      ...new Set([...Array.from({ length: 53 }, (_, i) => (i - 24) * 30), 525, 765, 825, setup.utc_offset_minutes]),
    ].sort((a, b) => a - b),
  );
  function offsetLabel(m: number) {
    const sign = m < 0 ? "-" : "+";
    const a = Math.abs(m);
    const utc = `UTC${sign}${pad(Math.floor(a / 60))}:${pad(a % 60)}`;
    return places[m] ? `${utc} — ${places[m]}` : utc;
  }

  /**
   * For a new log, default to this computer's UTC offset at the contest start rather than today's, so a log set up
   * in summer for a winter contest gets standard time. Stops once the operator picks an offset themselves.
   */
  let offsetChosen = false;
  function defaultOffset() {
    if (!isNew || offsetChosen) return;
    const start = new Date(`${startDate}T${startTime}:00Z`);
    if (!isNaN(start.getTime())) setup.utc_offset_minutes = -start.getTimezoneOffset();
  }
  defaultOffset();

  function contestChanged() {
    const c = contests.find((x) => x.id === setup.contest_id);
    if (!c) return;
    // A new log starts when the contest does: this running of it, or the next.
    const run = isNew ? nextRun(c, new Date()) : undefined;
    if (run) {
      const s = run.start;
      startDate = `${s.getUTCFullYear()}-${pad(s.getUTCMonth() + 1)}-${pad(s.getUTCDate())}`;
      startTime = `${pad(s.getUTCHours())}:${pad(s.getUTCMinutes())}`;
    } else {
      startTime = c.default_start_utc;
    }
    setup.serial_per_band = c.serial_per_band;
    setup.categories = Object.fromEntries(c.categories.map((f) => [f.key, f.default]));
    setup.bonus_bands = {};
    if (c.generic) {
      setup.generic = {
        name: "",
        duration_minutes: c.duration_minutes,
        bands: [...c.bands],
        cipher: "",
        cipher_label: "",
        include_rst: true,
      };
    }
    defaultOffset();
  }

  /** What you're doing, asked first in a new log: each picks its log type, and a contest shows the list of them. */
  const ACTIVITIES = [
    { key: "contest", label: "Contest", tip: "Choose the contest from the list" },
    { key: "everyday", label: "General Logging (DX)", tip: "Everyday logging: working parks and summits from home or anywhere, and DX. The park or summit goes with each contact for the hunter and chaser awards" },
    { key: "pota", label: "At a park (activating)", tip: "You're in a park (POTA, WWFF, AUSParks): your park goes with every contact, and their park too for park-to-park" },
    { key: "sota", label: "On a summit (activating)", tip: "You're on a summit (SOTA): your summit goes with every contact, and their summit too for summit-to-summit" },
  ] as const;
  type Activity = (typeof ACTIVITIES)[number]["key"];
  let activity = $state<Activity>(
    untrack(() =>
      setup.contest_id === "pota" || setup.contest_id === "sota"
        ? setup.contest_id
        : contests.find((c) => c.id === setup.contest_id)?.general
          ? "everyday"
          : "contest",
    ),
  );

  function pickActivity(a: Activity) {
    activity = a;
    // A contest: one on now, if there is one.
    const id = a === "everyday" ? "general" : a === "contest" ? ((current.on[0] ?? logTypes[0])?.id ?? "") : a;
    // A contest already chosen in the list is kept.
    if (a === "contest" && logTypes.some((c) => c.id === setup.contest_id)) return;
    if (!contests.some((c) => c.id === id)) return;
    setup.contest_id = id;
    contestChanged();
  }
  // A new log opened from a generic contest log starts on the first named contest, as the generic one isn't offered.
  untrack(() => {
    if (isNew && activity === "contest" && !logTypes.some((c) => c.id === setup.contest_id)) pickActivity("contest");
  });

  /** Where the grid locator came from, when QSOXchange filled it in; "" once it's typed. */
  let gridFrom = $state("");
  let gridApprox = $state(false);
  /** The grid was filled in by itself for a field log (not by Locate): leaving the field log puts the home grid back. */
  let gridAuto = false;
  /** Where you are, when it's known (not a park's listed position): for checking the park you type. */
  let here = $state<{ latitude: number; longitude: number } | null>(null);
  /** A park's listed position further than this from you is worth a second look (big parks are tens of km across). */
  const PARK_FAR_KM = 50;
  /** Typed by hand: from then on it's left alone. */
  let gridTyped = $state(false);
  let locating = $state(false);
  /** The home grid from Settings, as the form opened. */
  const homeGrid = untrack(() => setup.station.locator);
  /** Where to turn location on differs: Windows' Settings, or a Mac's System Settings. */
  const onWindows = typeof navigator !== "undefined" && /Windows/.test(navigator.userAgent);
  /** Location is turned off for QSOXchange in the system settings. */
  let gridDenied = $state(false);
  /** A field log (a park or summit activation), where the home grid is very likely wrong. */
  let fieldLog = $derived(contest?.number_rules === "pota" || contest?.number_rules === "sota");

  /** Parks near where you are, from the park lists on this computer, for a park log. */
  let nearParks = $state<(ParkInfo & { km: number })[]>([]);
  /** Set while the park list is being fetched for the first time. */
  let listNote = $state("");
  /** What's wrong with each typed park that isn't known: not in the list, or no list to check it against. */
  let parkProblems = $state<string[]>([]);
  /** The park field was filled in from where you are. */
  let parkSuggested = $state(false);

  /** A new park log needs POTA's park list to name and check parks offline: fetch it once, if it isn't here. */
  async function ensureParkList() {
    const status = await api.potaListStatus().catch(() => null);
    if (!status || status.count > 0) return;
    listNote = "Getting the POTA and VKFF park lists (once, about 12 MB), to name and check parks offline…";
    try {
      await api.potaListDownload();
      listNote = "";
    } catch {
      listNote = "The park lists couldn't be downloaded: parks can't be named or checked until they are (with internet).";
    }
  }

  async function suggestParks(latitude: number, longitude: number) {
    nearParks = await api.parksNear(latitude, longitude).catch(() => []);
    // An empty park box takes the nearest park, if it's close; the others are offered beside it.
    const first = nearParks[0];
    if (first && first.km <= 10 && !setup.sent_number.trim() && contest?.number_rules === "pota") {
      setup.sent_number = first.reference;
      parkSuggested = true;
      checkParks();
    }
  }

  function addPark(reference: string) {
    const refs = parkRefs(setup.sent_number);
    setup.sent_number = parkSuggested ? reference : [...refs.filter((r) => r !== reference), reference].join(", ");
    parkSuggested = false;
    checkParks();
  }

  async function checkParks() {
    const refs = parkRefs(setup.sent_number);
    if (!refs.length) {
      parkProblems = [];
      return;
    }
    const [infos, checkable] = await Promise.all([
      api.parkLookup(refs).catch(() => [] as (ParkInfo | null)[]),
      api.parksCheckable(refs).catch(() => refs.map(() => false)),
    ]);
    const km = (a: { latitude: number; longitude: number }, lat: number, lon: number) => {
      const rad = Math.PI / 180;
      const h =
        Math.sin(((lat - a.latitude) * rad) / 2) ** 2 +
        Math.cos(a.latitude * rad) * Math.cos(lat * rad) * Math.sin(((lon - a.longitude) * rad) / 2) ** 2;
      return 2 * 6371 * Math.asin(Math.sqrt(h));
    };
    parkProblems = refs.flatMap((r, i) => {
      const info = infos[i];
      if (info && here && info.latitude != null && info.longitude != null) {
        const d = km(here, info.latitude, info.longitude);
        return d > PARK_FAR_KM
          ? [`${r}'s listed position is ${Math.round(d)} km from where you are: check the park, or that you're there. (A big park can be this far across.)`]
          : [];
      }
      return info
        ? []
        : checkable[i]
          ? [`${r} isn't in the park list: check the number.`]
          : [`${r} can't be checked yet: the park list isn't on this computer.`];
    });
  }

  async function fillGrid(force = false) {
    if (gridTyped && !force) return;
    locating = true;
    try {
      const parks = contest?.number_rules === "pota" ? parkRefs(setup.sent_number) : [];
      const at = await locate(parks);
      gridDenied = locationDenied;
      if (!at || (gridTyped && !force)) return;
      // A park's listed position is only near you: it doesn't replace a better one.
      if (at.approximate && gridFrom && !gridApprox) return;
      setup.station.locator = at.locator;
      gridFrom = at.label;
      gridApprox = at.approximate;
      if (force) gridTyped = false;
      gridAuto = !force;
      if (!at.approximate) here = { latitude: at.latitude, longitude: at.longitude };
      if (!at.approximate && contest?.number_rules === "pota") await suggestParks(at.latitude, at.longitude);
      if (!at.approximate && contest?.number_rules === "pota") checkParks();
    } finally {
      locating = false;
    }
  }

  /** A park typed with no better position yet: the grid from the park's listed position. */
  async function parkGrid() {
    if (gridTyped || (gridFrom && !gridApprox) || contest?.number_rules !== "pota") return;
    const at = await fromParks(parkRefs(setup.sent_number));
    if (at && !gridTyped) {
      setup.station.locator = at.locator;
      gridFrom = at.label;
      gridApprox = true;
      gridAuto = true;
    }
  }

  // A new park or summit log looks for where you are as it's chosen; a park log first makes sure the park list is
  // here, so the parks near you can be found and named. An everyday or contest log keeps the home grid from
  // Settings (Locate is there for anyone who wants it), and gets it back if a field log had filled one in.
  $effect(() => {
    if (!isNew) return;
    const pota = contest?.number_rules === "pota";
    if (!fieldLog) {
      untrack(() => {
        if (gridAuto && !gridTyped) {
          gridAuto = false;
          setup.station.locator = homeGrid;
          gridFrom = "";
          gridApprox = false;
        }
      });
      return;
    }
    untrack(async () => {
      if (pota) await ensureParkList();
      await fillGrid();
    });
  });

  /** The contest restarts serials at 001 on each band for this category choice. */
  function wantsSeparateSerials(): boolean {
    const when = contest?.serial_per_band_when;
    const op = setup.categories["CATEGORY-OPERATOR"];
    const tx = setup.categories["CATEGORY-TRANSMITTER"];
    if (when === "multi_op") return op === "MULTI-OP";
    if (when === "multi_tx") return op === "MULTI-OP" && (tx === "TWO" || tx === "UNLIMITED");
    return false;
  }

  /** Follow the contest rule when the operator or transmitter category changes. A manual tick stays until then. */
  function applySerialRule() {
    if (!contest || contest.serial_per_band) return;
    setup.serial_per_band = wantsSeparateSerials();
  }

  /** The checked setup, ready to save; null (with the reason shown) if something's missing. */
  export function save(): LogSetup | null {
    error = "";
    // A general log has no contest period; its start is just when it was created.
    const start = general && isNew ? new Date() : new Date(`${startDate}T${startTime}:00Z`);
    if (isNaN(start.getTime())) {
      error = "Enter a valid start date and time.";
      return null;
    }
    if (!setup.station.callsign.trim()) {
      error = "Enter your callsign.";
      return null;
    }
    const sentProblem = contest?.exchange.includes("number") ? sentNumberProblem(contest, setup.sent_number) : null;
    if (sentProblem) {
      error = sentProblem;
      return null;
    }
    if (generic) {
      setup.generic.name = setup.generic.name.trim();
      setup.generic.cipher_label = setup.generic.cipher_label.trim();
      if (!setup.generic.name) {
        error = "Enter a name for the contest.";
        return null;
      }
      if (setup.generic.duration_minutes <= 0) {
        error = "Enter how long the contest runs.";
        return null;
      }
      setup.generic.bands = (contest?.bands ?? []).filter((b) => setup.generic.bands.includes(b));
      if (!setup.generic.bands.length) {
        error = "Choose at least one band.";
        return null;
      }
      if (setup.generic.cipher === "text" && !setup.generic.cipher_label) {
        error = "Enter a name for the exchange, such as Temp or Shire.";
        return null;
      }
    }
    if (contest?.number_list && sentMeaning === "") {
      const list = contest.number_list;
      error = `${setup.sent_number.trim().toUpperCase()} is not a listed ${list.item}${list.cq_zones ? " or a CQ zone" : ""}.`;
      return null;
    }
    const loc = setup.station.locator.trim();
    if (!isLocator(loc) || loc.length < 6) {
      error = "Enter your grid locator: 6 characters, or 8 or 10 for more precision.";
      return null;
    }
    const st = setup.station;
    const missing = (
      [
        ["name", st.name],
        ["email", st.email],
        ["city", st.city],
        ["state", st.state],
        ["country", st.country],
      ] as const
    )
      .filter(([, v]) => !v.trim())
      .map(([k]) => k);
    // Only a contest's Cabrillo header needs them: a park, a summit or everyday logging can do without.
    if (!general && missing.length) {
      error = `Enter your ${missing.join(", ")}.`;
      return null;
    }
    if ((!general || st.email.trim()) && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(st.email.trim())) {
      error = "Enter a valid email address.";
      return null;
    }
    st.name = st.name.trim();
    st.email = st.email.trim();
    st.city = st.city.trim();
    st.state = st.state.trim();
    st.country = st.country.trim();
    setup.station.locator = loc;
    setup.start = start.toISOString();
    setup.station.callsign = setup.station.callsign.trim().toUpperCase();
    setup.station.operators = setup.station.operators.trim().toUpperCase();
    setup.sent_number =
      contest?.number_rules === "pota"
        ? parkRefs(setup.sent_number).join(", ")
        : contest?.number_rules === "sota"
          ? (summitRef(setup.sent_number) ?? setup.sent_number.trim().toUpperCase())
          : contest?.number_list || contest?.number_rules !== "plain"
          ? setup.sent_number.trim().replace(/\s+/g, " ").toUpperCase()
          : setup.sent_number.trim();
    error = "";
    return $state.snapshot(setup) as LogSetup;
  }
  /** A new park log with parks to offer or a park typed: its column beside the form. */
  let showParkSide = $derived(isNew && contest?.number_rules === "pota" && (nearParks.length > 0 || parkRefs(setup.sent_number).length > 0));
  /** A new log with the station details already filled in shows them as one line, to fit
   * without scrolling; Change… opens them. */
  let st = $derived(setup.station);
  /** The mark on what a contest's Cabrillo header needs: nothing's needed in a general log. */
  let req = $derived(general ? "" : " *");
  let stationOpen = $state(
    untrack(() => !(isNew && ["name", "email", "city", "state", "country"].every((k) => String((setup.station as unknown as Record<string, unknown>)[k] ?? "").trim()))),
  );
</script>

  <div class="fit">
  <div class="grid" class:withpark={showParkSide}>
    <section>
      <h3>{general ? "Log" : "Contest"}</h3>
      {#if isNew}
        <label>
          Type of log
          <select
            value={activity}
            title={ACTIVITIES.find((a) => a.key === activity)?.tip}
            onchange={(e) => pickActivity(e.currentTarget.value as Activity)}
          >
            {#each ACTIVITIES as a (a.key)}
              <option value={a.key} title={a.tip}>{a.label}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if activity === "everyday" && isNew}
        <p class="hint words">
          Hunting parks or chasing summits from home: log them here. Bring back the park spots with ＋ Park spots at the
          foot of the side panels and click one, or put the park or summit in the contact's edit window, and it goes
          with the contact for the hunter and chaser awards. Out at a park or on a
          summit yourself? Pick that instead, even if you also work other parks and summits from there.
        </p>
      {/if}
      <label class:hidden={isNew && activity !== "contest"}>
        {isNew ? "Contest" : "Log type"}
        <select bind:value={setup.contest_id} onchange={contestChanged} disabled={!isNew}>
          <!-- The generic contest first, then the contests by where they're from. A new log's general log types are
               picked from "Type of log", so its list is contests only; an existing log shows its own. -->
          {#if current.on.length}
            <optgroup label="On now">
              {#each current.on as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
            </optgroup>
          {/if}
          {#if current.soon.length}
            <optgroup label="Coming up (7 days)">
              {#each current.soon as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
            </optgroup>
          {/if}
          {#each logTypes.filter((c) => !c.region) as c (c.id)}
            <option value={c.id}>{c.name}</option>
          {/each}
          {#each regions as r (r)}
            <optgroup label={r}>
              {#each logTypes.filter((c) => c.region === r) as c (c.id)}
                <option value={c.id}>{c.name}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </label>
      {#if contest?.number_rules === "pota"}
        <p class="hint words">
          For activating a park: put its POTA park (AU-1961; several, for an n-fer), its WWFF reference (VKFF-0195) and
          its AUSParks park (AUS-0133) below, with commas.
        </p>
        <details class="more hint words">
          <summary>More about park activations</summary>
          Each station counts once per band and mode on each UTC day. POTA needs ten contacts at a
          park in one UTC day (sessions that day add up); VKFF needs ten, and WWFF elsewhere 44, which can be built up over
          several activations; AUSParks needs ten, which can be built up over any number of visits to the park (from
          1 January 2027). Any mode counts, VHF and UHF simplex too, but not through a repeater, IRLP or EchoLink. You
          and your gear must be inside the park. Type the other station's park in Park for a park-to-park contact.
          Afterwards, Log › Park upload files makes the files for pota.app and for the WWFF (VKFF) log manager: send them
          even with fewer contacts than an activation needs, so the hunters get credit. AUSParks' upload file is to come,
          once AUSParks publishes its format.
        </details>
      {:else if contest?.number_rules === "sota"}
        <p class="hint words">
          For activating a summit: put its SOTA reference (W4C/CM-001) below. A reference is the association, a slash,
          the region, a dash and the summit's number in that region: in W4C/CM-001, W4C is the Carolinas association,
          CM its Central Mountains region and 001 the summit.
        </p>
        <details class="more hint words">
          <summary>More about summit activations</summary>
          Type it with or without the dash and in any case, and it's
          tidied to that form. A summit is activated, and scores its points, with contacts with four different stations
          on one UTC day; each station counts once. Type the other station's summit in Their summit for a summit-to-summit
          contact. You must be inside the activation zone, and not arrive by motor vehicle. Contacts aren't sent to the online logs as they're logged: back home, Upload new
          contacts sends them, and Export ADIF makes the file for the SOTA database (with MY_SOTA_REF and SOTA_REF).
        </details>
      {:else if general}
        <p class="hint">
          For everyday operating and chasing DX: no contest period, scoring or dupes. Shows each station's country and
          whether it's a new one for you. Import your existing log with Import ADIF once it's created.
        </p>
      {:else if generic}
        <p class="hint">
          For a contest that is not in the list. Choose the exchange. Nothing is marked a dupe and nothing is scored;
          Cabrillo carries the contacts to the contest manager, with the contact count as the claimed score.
        </p>
      {:else if contest?.rules_url}
        <p class="hint">Rules: {contest.rules_url}</p>
      {/if}
      {#if !general}
        <div class="row">
          <label>
            Start date (UTC)
            <input type="date" bind:value={startDate} onchange={defaultOffset} />
          </label>
          <label>
            Start time (UTC)
            <input type="time" bind:value={startTime} onchange={defaultOffset} />
          </label>
        </div>
        {#if generic}
          <label class="plain">
            Contest name
            <input bind:value={setup.generic.name} placeholder="e.g. QRP Hours" />
          </label>
          <label>
            Length (hours)
            <input
              type="number"
              min="0.5"
              step="0.5"
              value={setup.generic.duration_minutes / 60}
              onchange={(e) => (setup.generic.duration_minutes = Math.round(Number(e.currentTarget.value) * 60))}
            />
          </label>
          <div class="bands">
            Bands
            <div class="ticks">
              {#each contest?.bands ?? [] as b (b)}
                <label class="check">
                  <input
                    type="checkbox"
                    checked={setup.generic.bands.includes(b)}
                    onchange={(e) => {
                      const on = e.currentTarget.checked;
                      setup.generic.bands = on
                        ? [...setup.generic.bands, b]
                        : setup.generic.bands.filter((x) => x !== b);
                    }}
                  />
                  {b}
                </label>
              {/each}
            </div>
          </div>
          <label class="plain">
            Exchange
            <select bind:value={setup.generic.cipher}>
              <option value="">None</option>
              <option value="serial">Serial number</option>
              <option value="locator">Grid locator</option>
              <option value="text">Text</option>
            </select>
          </label>
          {#if setup.generic.cipher === "text"}
            <label class="plain">
              Exchange name
              <input bind:value={setup.generic.cipher_label} placeholder="e.g. Temp or Shire" />
            </label>
          {/if}
          <label class="check">
            <input type="checkbox" bind:checked={setup.generic.include_rst} />
            Exchange RST
          </label>
        {/if}
        {#if localTime}
          <label>
            Your local time zone during the contest
            <select bind:value={setup.utc_offset_minutes} onchange={() => (offsetChosen = true)}>
              {#each offsets as o (o)}
                <option value={o}>{offsetLabel(o)}</option>
              {/each}
            </select>
          </label>
          <p class="hint">
            Contacts from {localTime.from} to {localTime.to} your local time score ×{localTime.factor}.
          </p>
        {/if}
      {/if}

      <h3>{general ? "Station" : "Exchange"}</h3>
      <div class="row">
        <label>
          Callsign
          <input class="mono" bind:value={setup.station.callsign} autocapitalize="characters" />
        </label>
        <label>
          Grid locator *
          <span class="gridrow">
            <input
              class="mono"
              bind:value={setup.station.locator}
              maxlength="10"
              oninput={() => {
                gridTyped = true;
                gridFrom = "";
              }}
            />
            <button
              type="button"
              class="locate"
              disabled={locating}
              onclick={() => fillGrid(true)}
              title="Find where you are: this device's location, a GPS plugged in, your last known position, or your park's listed position"
              >{locating ? "Locating…" : "Locate"}</button
            >
          </span>
        </label>
        {#if gridFrom}
          <p class="hint words" class:approx={gridApprox}>Grid {gridFrom}.</p>
        {:else if locating}
          <p class="hint words">Looking for where you are…</p>
        {:else if fieldLog && !gridTyped && isNew}
          <p class="hint words approx">
            {setup.station.locator && setup.station.locator === homeGrid ? "This is your home grid, from Settings. " : ""}
            {gridDenied
              ? `Location is turned off for QSOXchange: turn it on in ${onWindows ? "Settings › Privacy & security › Location (Location services, and Let desktop apps access your location)" : "System Settings › Privacy & Security › Location Services"}, then press Locate. Or type your grid, or your park.`
              : "No location found: press Locate, or type your grid, or your park and it's worked out from there."}
          </p>
        {/if}
      </div>
      {#if contest?.exchange.includes("number")}
        {@const list = contest.number_list}
        <label class:coded={list}>
          {contest.number_rules === "pota" ? "Your park (or parks)" : contest.number_rules === "sota" ? "Your summit" : `${contest.number_label} (sent)`}
          {#if list}
            <input
              class="mono"
              bind:value={setup.sent_number}
              oninput={() => (setup.sent_number = setup.sent_number.toUpperCase())}
              onkeydown={(e) => sentSuggest?.key(e)}
              onfocus={() => (sentFocused = true)}
              onblur={() => (sentFocused = false)}
              spellcheck="false"
              placeholder="Code or place"
            />
            <CodeSuggest
              bind:this={sentSuggest}
              {contest}
              typed={setup.sent_number}
              open={sentFocused}
              onpick={(code) => (setup.sent_number = code)}
            />
          {:else}
            <input
              class="mono"
              bind:value={setup.sent_number}
              oninput={() => {
                parkSuggested = false;
                if (contest.number_rules !== "plain") setup.sent_number = setup.sent_number.toUpperCase();
              }}
              onblur={() => {
                parkGrid();
                if (contest?.number_rules === "pota") checkParks();
              }}
              inputmode={contest.number_rules === "plain" ? "numeric" : "text"}
              placeholder={sentHint[contest.number_rules] ?? ""}
            />
          {/if}
        </label>
        {#if contest.number_rules === "pota" && isNew}
          {#if listNote}<p class="hint words">{listNote}</p>{/if}
          {#if parkSuggested}<p class="hint words approx">The park nearest you, from the park list: check it's the one you're in.</p>{/if}
          {#each parkProblems as problem (problem)}<p class="hint words approx">{problem}</p>{/each}
        {/if}
        {#if contest.number_rules === "pota"}
          <TwinHint value={setup.sent_number} onadd={(r) => (setup.sent_number = [...parkRefs(setup.sent_number), r].join(", "))} />
        {/if}
        {#if list}
          {#if contest.number_list_error}
            <p class="hint warn">{contest.number_list_error}. Until then, codes can't be checked.</p>
          {:else if sentMeaning}
            <p class="hint words">{sentMeaning}</p>
          {:else if sentMeaning === "" && !codeMatches(contest, setup.sent_number).length}
            <p class="hint warn">Not a listed {list.item}{list.cq_zones ? " or a CQ zone" : ""}.</p>
          {:else}
            <p class="hint words">
              VK stations send their {list.item} code{list.cq_zones ? "; stations outside VK send their CQ zone" : ""}.
              Checked against {list.file} ({Object.keys(contest.number_names).length} {list.item}s).
            </p>
          {/if}
        {/if}
      {/if}
      {#if generic && setup.generic.cipher === "serial"}
        <label class="check">
          <input type="checkbox" bind:checked={setup.serial_per_band} />
          Separate serial numbers on each band
        </label>
      {:else if contest?.serial_per_band}
        <p class="hint">Serial numbers run separately on each band in this contest.</p>
      {:else if contest?.exchange.includes("serial")}
        <label class="check">
          <input type="checkbox" bind:checked={setup.serial_per_band} />
          Separate serial numbers on each band
        </label>
        {#if wantsSeparateSerials()}
          <p class="hint">
            {contest?.serial_per_band_when === "multi_tx"
              ? "Multi-transmitter stations start serial numbers at 001 on each band."
              : "Multi-operator stations start serial numbers at 001 on each band."}
          </p>
        {/if}
      {/if}

    </section>

    <!-- A new park log: the parks near you and the park's details and map, beside the form where there's room,
         straight after the park box where there isn't. -->
    {#if showParkSide}
    <section class="parkside">
      <h3>Your park</h3>
      {#if nearParks.length}
        <div class="near">
          <span>Parks near you:</span>
          {#each nearParks as p (p.reference)}
            <button type="button" onclick={() => addPark(p.reference)} title="{p.name}, {p.location}: its listed position is {p.km.toFixed(1)} km away">
              {p.reference} · {p.km < 1 ? "<1" : p.km.toFixed(0)} km · {p.name}
            </button>
          {/each}
        </div>
        {#if here}
          <NearbyMap
            latitude={here.latitude}
            longitude={here.longitude}
            parks={nearParks}
            chosen={parkRefs(setup.sent_number)}
            onpick={addPark}
          />
        {/if}
      {/if}
      {#if parkRefs(setup.sent_number).length}<ParkCard side references={parkRefs(setup.sent_number)} />{/if}
    </section>
    {/if}

    {#if contest?.categories.length || (contest && isRover(contest, setup))}
    <section>
      {#if contest?.categories.length}<h3>Categories</h3>{/if}
      {#each contest?.categories ?? [] as cat (cat.key)}
        <label class:plain={!!cat.label}>
          {cat.label || cat.key.replace("CATEGORY-", "").toLowerCase()}
          <select
            bind:value={setup.categories[cat.key]}
            onchange={(e) => {
              if (cat.key === "CATEGORY-OPERATOR" || cat.key === "CATEGORY-TRANSMITTER") {
                setup.categories[cat.key] = e.currentTarget.value;
                applySerialRule();
              }
            }}
          >
            {#each cat.options as opt (opt)}
              <option value={opt}>{opt || "(none)"}</option>
            {/each}
          </select>
        </label>
      {/each}
      {#if contest && isRover(contest, setup)}
        {@const item = contest.number_list?.item ?? contest.number_label.toLowerCase()}
        <p class="hint words">
          Rovers must activate at least two {item}s. When you move, click Moved… next to Sent on the entry line and
          choose the new {item}{contest.rover?.move_minutes
            ? `, then wait ${contest.rover.move_minutes} minutes after your last contact before the next one`
            : ""}.
        </p>
      {/if}
    </section>
    {/if}

    <section>
      {#if !stationOpen}
        <div class="folded">
          <h3>{general ? "Station details" : "Station details (Cabrillo header)"}</h3>
          <span>{[st.name, [st.city, st.state].filter(Boolean).join(", "), st.country].filter(Boolean).join(" · ")}</span>
          <button type="button" onclick={() => (stationOpen = true)}>Change…</button>
        </div>
      {:else}
      <h3>{general ? "Station details" : "Station details (Cabrillo header)"}</h3>
      <div class="row">
        {#if !general}
          <label>Operators <input class="mono" bind:value={setup.station.operators} placeholder="VK3ABC VK3XYZ" /></label>
        {/if}
        <label>Name{req} <input bind:value={setup.station.name} /></label>
      </div>
      <div class="row">
        <label>Email{req} <input type="email" bind:value={setup.station.email} /></label>
        <label>Club <input bind:value={setup.station.club} /></label>
      </div>
      <label>Address <input bind:value={setup.station.address} /></label>
      <div class="row">
        <label>City{req} <input bind:value={setup.station.city} /></label>
        <label>State{req} <input bind:value={setup.station.state} /></label>
      </div>
      <div class="row">
        <label>Postcode <input bind:value={setup.station.postcode} /></label>
        <label>Country{req} <input bind:value={setup.station.country} /></label>
      </div>
      {#if !general}
        <label>Location <input bind:value={setup.location} placeholder="e.g. VIC" /></label>
        <label>Soapbox <textarea rows="2" bind:value={setup.soapbox}></textarea></label>
      {/if}
      {/if}
      {#each bandBonuses as b (b.category)}
        <div class="bands">
          {b.label || `${b.value} x${b.factor} on`}
          <div class="ticks">
            {#each contest?.bands ?? [] as band (band)}
              <label class="check">
                <input
                  type="checkbox"
                  checked={bonusBands(b).includes(band)}
                  onchange={(e) => toggleBonusBand(b, band, e.currentTarget.checked)}
                />
                {band}
              </label>
            {/each}
          </div>
        </div>
      {/each}
    </section>
  </div>
  </div>
  {#if error}
    <p class="error">{error}</p>
  {/if}


<style>
  /* Three columns where there's room (contest and exchange, categories, station), fewer in a narrow window: the
     whole form fits without scrolling. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    gap: 20px;
  }
  /* A new park log: the form on the left, the park on the right with the station details under it. In a
     narrow or portrait window, one column: the park straight after the park box. */
  .fit {
    container-type: inline-size;
  }
  .grid.withpark {
    grid-template-columns: minmax(0, 1fr);
  }
  @container (min-width: 640px) {
    .grid.withpark {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
    .grid.withpark > section:first-child {
      grid-row: span 2;
    }
  }
  .more summary {
    cursor: pointer;
    color: var(--label);
  }
  .folded {
    margin: 0;
    display: flex;
    gap: 10px;
    align-items: center;
    font-size: 0.9rem;
  }
  .folded h3 {
    margin: 0;
  }
  .folded span {
    flex: 1;
    min-width: 0;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h3 {
    margin: 8px 0 0;
    font-size: 0.85rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  h3:first-child {
    margin-top: 0;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.9rem;
    font-weight: 600;
    text-transform: capitalize;
  }
  .hidden {
    display: none;
  }
  .gridrow {
    display: flex;
    gap: 6px;
  }
  .gridrow input {
    flex: 1;
    min-width: 9ch;
  }
  .locate {
    text-transform: none;
    padding: 2px 8px;
    font-size: 0.8rem;
  }
  .near {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    font-size: 0.85rem;
  }
  .near span {
    width: 100%;
  }
  /* Two to a row, so the park column fits beside the form without scrolling; hover for the whole name. */
  .parkside .near button {
    max-width: calc(50% - 2px);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .near button {
    text-transform: none;
    font-size: 0.8rem;
    padding: 2px 6px;
  }
  .hint.approx {
    color: var(--warn, #d9a441);
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    text-transform: none;
  }
  label.plain {
    text-transform: none;
  }
  .bands {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
  }
  .ticks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
  }
  /* Two to a row, each half the width: boxes shrink to fit rather than push the column wider. */
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 8px;
  }
  .row > label,
  .row input,
  section input,
  section select,
  section textarea {
    min-width: 0;
    width: 100%;
    box-sizing: border-box;
  }
  label.check input {
    width: auto;
  }
  label.coded {
    position: relative;
  }
  .hint {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
    word-break: break-all;
  }
  /* Hints that are sentences, not URLs: wrap between words. */
  .hint.words,
  .hint.warn {
    word-break: normal;
  }
  .hint.warn {
    color: var(--warn);
  }
</style>
