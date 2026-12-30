<script lang="ts">
  import { looksLikeCall } from "$lib/fieldcmd";
  import { tick, untrack } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { namedMode, spotMode } from "$lib/bandplan";
  import KeyerBar from "./KeyerBar.svelte";
  import { esmAction, type EsmAction } from "$lib/esm";
  import LevelMeter from "./LevelMeter.svelte";
  import CodeSuggest from "./CodeSuggest.svelte";
  import {
    api,
    defaultRst as rstFor,
    reportProblem,
    errorText,
    dateTimeText,
    generalMode,
    isConfirmed,
    isFutureQsoTime,
    isRover,
    modeClass,
    numberMeaning,
    parseDateTimeText,
    zoneLabel,
    type CheckResult,
    type ContestDef,
    type KeyerConfig,
    type Need,
    type LogSetup,
    type QrzInfo,
    type QsoInput,
    type KeySet,
    type QsoRow,
    type RigStatus,
    type ScpMatches,
    type Spot,
    type ParkSpot,
  } from "$lib/api";
  import { PARK_REF, parkRefs } from "$lib/exchange";
  import TwinHint from "./TwinHint.svelte";
  import { spottedPark } from "$lib/huntspot";
  import Countdown from "./Countdown.svelte";
  import { needIndex } from "$lib/needed.svelte";
  import { countrySlots } from "$lib/needed";

  let {
    contest,
    operators = [],
    operator = $bindable(""),
    bandLock = null,
    huntSpots = false,
    setup,
    rig,
    logVersion,
    worked,
    qrzEnabled,
    keyer,
    onkeyerchange,
    onkeyersettings,
    onlog,
    onmove,
    ongoband,
    onedit,
    onnotice,
    onspotbox,
    onlookup,
    check = $bindable(null),
    call = $bindable(""),
    spots = [],
    qsos = [],
    band = $bindable(""),
    freqKhz = $bindable(null),
  }: {
    contest: ContestDef;
    /** A multi-operator log's operators, from the log setup: who's at the radio is picked from them. None hides it. */
    operators?: string[];
    /** Who's at the radio: logged with each contact. "" for the station itself. */
    operator?: string;
    /** Multi-operator, single-transmitter: the band the 10-minute rule holds the station on, and until when. */
    bandLock?: { band: string; until: number } | null;
    /** Whether the Park spots tile is showing: a typed call is looked up in the park spots only then (or in a
     * summit log), so a log that isn't hunting doesn't fetch them for every call. */
    huntSpots?: boolean;
    setup: LogSetup;
    rig: RigStatus;
    /** Changes whenever the log changes, so dupe checks are refreshed. */
    logVersion: number;
    /** Calls already in the log, highlighted in the Super Check Partial list. */
    worked: Set<string>;
    qrzEnabled: boolean;
    /** Voice keyer settings, for the F-key bar; none until settings load. */
    keyer: KeyerConfig | null;
    onkeyerchange: (config: KeyerConfig) => void;
    /** Open the voice keyer settings (right-clicking an F-key). */
    onkeyersettings?: () => void;
    onlog: (input: QsoInput) => Promise<void>;
    /** A rover has moved: choose the code it sends from now on. */
    onmove: () => void;
    /** A band clicked on the strip: go there (tuning the radio, where it can). */
    ongoband?: (band: string) => void;
    /** Edit the most recent contact. */
    onedit?: () => void;
    /** Say something in the toolbar. */
    onnotice?: (text: string, isError?: boolean) => void;
    /** Spot the call on the entry line: the spot box, with its frequency and a comment to start from. */
    onspotbox?: (spot: { call: string; freq: number | null; comment: string; mode: string; reference: string }) => void;
    /** Look a station up, from a spot on the spectrum. */
    onlookup?: (spot: Spot) => void;
    check?: CheckResult | null;
    /** The callsign being typed. */
    call?: string;
    /** Recent cluster spots and the log, for the band spectrum in general logs. */
    spots?: Spot[];
    qsos?: QsoRow[];
    /** The band on the entry line. */
    band?: string;
    /** The radio's frequency, while the entry line follows it (for the band spectrum). */
    freqKhz?: number | null;
  } = $props();
  let sentRst = $state("");
  let rcvdRst = $state("");
  let rcvdNr = $state("");
  let rcvdExch = $state("");
  let sentExch = $state("");
  let rcvdLoc = $state("");
  let name = $state("");
  let comment = $state("");
  let mode = $state("");
  let followRig = $state(true);
  let manualTime = $state(false);
  let timeText = $state("");
  let futureTime = $derived(manualTime && isFutureQsoTime(parseDateTimeText(timeText)));
  let error = $state("");
  let busy = $state(false);

  let callInput: HTMLInputElement | undefined = $state();
  /** Run or S&P, from the keyer bar: Run contacts aren't spotted on the SDR. None without the keyer bar. */
  let keySet = $state<KeySet | null>(null);
  let keyerBar: KeyerBar | undefined = $state();
  /** For ESM: our exchange (F2) has gone out for the contact on the line, and the call it went to. */
  let exchSent = $state(false);
  let sentCall = "";
  let nrInput: HTMLInputElement | undefined = $state();
  let exchInput: HTMLInputElement | undefined = $state();
  let sentExchInput: HTMLInputElement | undefined = $state();
  let locInput: HTMLInputElement | undefined = $state();
  let rstInput: HTMLInputElement | undefined = $state();
  let rstSentInput: HTMLInputElement | undefined = $state();
  let nameInput: HTMLInputElement | undefined = $state();
  let commentInput: HTMLInputElement | undefined = $state();
  let logButton: HTMLButtonElement | undefined = $state();

  let hasNr = $derived(contest.exchange.includes("serial"));
  let hasExch = $derived(contest.exchange.includes("number"));
  let hasText = $derived(contest.exchange.includes("text"));
  let hasLoc = $derived(contest.exchange.includes("locator"));
  let hasRst = $derived(contest.exchange.includes("rst"));
  /** A fixed-shape exchange (zone, state or power, Sweepstakes parts): capitals, and spaces are typed. */
  let structured = $derived(contest.number_rules !== "plain");
  const exchHint: Record<string, string> = { cq_zone: "zone", arrl_dx: "state / power", sweepstakes: "A 72 CT", jidx: "pref / zone", age: "age", cq160: "state / zone", iaru: "zone / HQ", arrl10: "state", field_day: "3A CT", cwt: "NAME 1234", naqp: "NAME CA", alara: "NAME YL", iota: "IOTA ref", yudx: "county", cq_ww_rtty: "zone (state)", home: "code / serial" };
  let general = $derived(contest.general);
  let defaultRst = $derived(rstFor(mode));
  /** As long as the mode's report and no longer: 59 on phone, 599 on CW and RTTY, and room for -12 or +05 for FT8 and the like. */
  let rstLength = $derived(defaultRst ? defaultRst.length : 4);

  /**
   * The report fields hold the mode's usual report (59 on phone, 599 on CW and RTTY) from the start, as in N1MM+.
   * Arriving in one puts the cursor at its end, so Backspace and a digit make 59 a 55; Tab or Space carries on.
   * Modes that send dB reports have no usual one, so the field stays empty for them.
   */
  function fillReport(el: HTMLInputElement, which: "sent" | "rcvd") {
    if (defaultRst) {
      if (which === "sent" && !sentRst) sentRst = defaultRst;
      if (which === "rcvd" && !rcvdRst) rcvdRst = defaultRst;
    }
    // After Tab or Space, which select the whole field.
    tick().then(() => el.setSelectionRange(el.value.length, el.value.length));
  }

  // The usual report, filled in, follows the mode when it changes (59 to 599 on CW, none on FT8). An empty field takes
  // it too, so a new contact starts with it.
  let lastDefault = untrack(() => defaultRst);
  $effect(() => {
    const d = defaultRst;
    untrack(() => {
      if (sentRst === lastDefault) sentRst = d;
      if (rcvdRst === lastDefault) rcvdRst = d;
      lastDefault = d;
    });
  });
  // Filled in from the start, as when the line is cleared.
  untrack(() => {
    if (!sentRst) sentRst = defaultRst;
    if (!rcvdRst) rcvdRst = defaultRst;
  });

  /** Capitals as it's typed, without moving the cursor: rewriting the text would put it at the end. */
  function upper(el: HTMLInputElement, set: (v: string) => void) {
    const up = el.value.toUpperCase();
    if (up === el.value) return;
    const [a, b] = [el.selectionStart, el.selectionEnd];
    set(up);
    tick().then(() => a != null && b != null && el.setSelectionRange(a, b));
  }
  let sentProblem = $derived(hasRst ? reportProblem(mode, sentRst) : null);
  let rcvdProblem = $derived(hasRst ? reportProblem(mode, rcvdRst) : null);
  /** What's wrong with the reports, shown in the status line until fixed. */
  let rstProblem = $derived(
    sentProblem ? `RST sent ${sentProblem}` : rcvdProblem ? `RST rcvd ${rcvdProblem}` : "",
  );
  // Band and mode follow the radio only while it reports a frequency.
  let rigDriven = $derived(followRig && rig.connected && rig.freq_hz != null);
  // The radio has taken over: the time box is hidden, so a typed time mustn't stay in use unseen.
  $effect(() => {
    if (rigDriven) untrack(() => manualTime) && (manualTime = false);
  });

  $effect(() => {
    // General logs list every band from 2190m up; start on 20m rather than the first.
    if (!contest.bands.includes(band)) band = contest.general && contest.bands.includes("20m") ? "20m" : contest.bands[0];
    if (!contest.modes.includes(mode)) mode = contest.modes[0];
  });

  $effect(() => {
    if (!rigDriven) return;
    if (rig.band && contest.bands.includes(rig.band)) band = rig.band;
    if (general) {
      const m = rig.rig_mode ? generalMode(rig.rig_mode, untrack(() => mode)) : null;
      if (m && contest.modes.includes(m)) mode = m;
    } else if (rig.mode && contest.modes.includes(rig.mode)) mode = rig.mode;
    freqKhz = rig.freq_hz != null ? rig.freq_hz / 1000 : null;
  });

  /** Your power, in watts (5, 0.5, 100): kept with each contact as TX_PWR, from contact to contact, and on this
   * computer between logs, as a rig's is. Empty: none kept. */
  const POWER_KEY = "qsoxchange.entry.power";
  let power = $state(
    (() => {
      try {
        return localStorage.getItem(POWER_KEY) ?? "";
      } catch {
        return "";
      }
    })(),
  );
  $effect(() => {
    const p = power;
    try {
      localStorage.setItem(POWER_KEY, p);
    } catch {
      // Not kept: it lasts until QSOXchange closes.
    }
  });
  /** The power as a number of watts, or "" for none (or nonsense, which the box shows as wrong). */
  const watts = $derived.by(() => {
    const w = Number(power.trim().replace(/w$/i, "").replace(",", "."));
    return power.trim() && w > 0 && w <= 2000 ? String(w) : "";
  });

  /** `useKnown` falls back to the locator and number last received from this station, but only from a check of the call
   * as it is now: one typed in the moment before (corrected, and Enter pressed before the next check) is another's. */
  function input(useKnown: boolean): QsoInput {
    useKnown &&= checkedFor === call.trim().toUpperCase();
    return {
      time: manualTime ? parseDateTimeText(timeText) : null,
      call: call.trim().toUpperCase(),
      band,
      mode,
      freq_khz: rigDriven ? freqKhz : null,
      sent_rst: sentRst.trim(),
      rcvd_rst: rcvdRst.trim(),
      rcvd_nr: rcvdNr.trim(),
      rcvd_exch: rcvdExch.trim() || (useKnown ? check?.known_exch : "") || "",
      sent_exch: sentExch.trim(),
      rcvd_locator: rcvdLoc.trim() || (useKnown ? check?.known_locator : "") || "",
      name: name.trim() || (useKnown ? knownName : "") || "",
      qth: "",
      comment: comment.trim(),
      power: general ? watts : "",
      run: keySet === "run",
      // For WAS: QRZ.com's state for this call (the lookup is cleared whenever the call changes).
      state: useKnown ? (qrz?.state ?? "") : "",
      // A hunted park, from a park spot clicked, while the call is still the spot's.
      park: huntPark && huntFor === call.trim().toUpperCase() ? huntPark.reference : "",
    };
  }

  let checkSeq = 0;
  /** The call `check` was made for. */
  let checkedFor = $state("");
  $effect(() => {
    const draft = input(false);
    logVersion;
    const seq = ++checkSeq;
    const timer = setTimeout(async () => {
      try {
        const result = await api.checkQso(draft);
        if (seq === checkSeq) {
          check = result;
          checkedFor = draft.call;
        }
      } catch {
        if (seq === checkSeq) check = null;
      }
    }, 80);
    return () => clearTimeout(timer);
  });

  let scp = $state<ScpMatches | null>(null);
  let qrz = $state<QrzInfo | null>(null);
  let qrzError = $state("");
  /** The last contact with this station that has a name or QTH, from the log. */
  let fromLog = $derived.by(() => {
    const previous = check?.previous ?? [];
    for (let i = previous.length - 1; i >= 0; i--) {
      if (previous[i].name || previous[i].qth) return previous[i];
    }
    return null;
  });

  /** The number field takes codes from an official list (e.g. VK Shires "BU4"), not just digits. */
  let coded = $derived(!!contest.number_list);
  let exchSuggest = $state<CodeSuggest>();
  let exchFocused = $state(false);
  /** What the received code stands for, e.g. "Bundaberg, Qld" or "CQ zone 32". */
  let exchMeaning = $derived.by(() => {
    const code = rcvdExch.trim() || check?.known_exch || "";
    return hasExch && code ? numberMeaning(contest, code) : null;
  });

  // A park activation: the other station's park(s) as typed, named from what's kept offline (POTA's downloaded list,
  // or parks looked up before).
  let pota = $derived(contest.number_rules === "pota");
  let theirParks = $state<{ reference: string; name: string }[]>([]);
  $effect(() => {
    const refs = pota ? parkRefs(rcvdExch).filter((r) => PARK_REF.test(r)) : [];
    if (!refs.length) {
      theirParks = [];
      return;
    }
    let current = true;
    api
      .parkLookup(refs)
      .then((infos) => current && (theirParks = refs.map((reference, i) => ({ reference, name: infos[i]?.name ?? "" }))))
      .catch(() => {});
    return () => (current = false);
  });

  // The 10-minute rule's countdown: ticks while it holds the station on a band.
  let lockNow = $state(Date.now());
  $effect(() => {
    if (!bandLock) return;
    lockNow = Date.now();
    const t = setInterval(() => (lockNow = Date.now()), 10_000);
    return () => clearInterval(t);
  });

  /** A park spot clicked in a log that isn't a park activation: the park the station's in, logged with it. */
  let huntPark = $state<{ reference: string; name: string; spotted?: string } | null>(null);
  let huntFor = $state("");

  // Hunting: a typed call that's spotted at a park gets its park(s) filled in, from POTA's and ParksnPeaks' spots.
  // Needs the internet; without it nothing is filled in, and the park can still be typed in the contact afterwards.
  let spotCache: { at: number; spots: Promise<ParkSpot[]> } | null = null;
  function currentSpots(): Promise<ParkSpot[]> {
    if (!spotCache || Date.now() - spotCache.at > 60_000) {
      spotCache = { at: Date.now(), spots: api.parkSpots().catch(() => []) };
    }
    return spotCache.spots;
  }
  /** A spot for the typed call on another band: offered beside the call, not filled in, as the activator may have
   * moved on since. */
  let spotOffer = $state<{ park: string; name: string; band: string; call: string } | null>(null);
  $effect(() => {
    const key = callKey;
    const onBand = band;
    const looking = contest.number_rules === "sota" || huntSpots;
    if (!general || contest.number_rules === "pota" || !looking || !plausible || untrack(() => huntFor) === key) return;
    const timer = setTimeout(async () => {
      const p = spottedPark(key, await currentSpots(), onBand);
      if (!p || key !== untrack(() => callKey) || untrack(() => huntFor) === key) return;
      if (p.onMyBand) {
        huntPark = { reference: p.park, name: p.name, spotted: `Spotted at this park on ${p.band}` };
        huntFor = key;
      } else {
        spotOffer = { park: p.park, name: p.name, band: p.band, call: key };
      }
    }, 400);
    return () => clearTimeout(timer);
  });
  function takeOffer() {
    if (!spotOffer) return;
    huntPark = { reference: spotOffer.park, name: spotOffer.name, spotted: `Spotted at this park on ${spotOffer.band || "another band"}` };
    huntFor = spotOffer.call;
    spotOffer = null;
  }

  let callKey = $derived(call.trim().toUpperCase());
  /** The name the log or QRZ.com already has for this station, used when left blank. */
  let knownName = $derived(check?.known_name ?? qrz?.name ?? "");
  let plausible = $derived(/^[A-Z0-9/]{3,}$/.test(callKey) && /\d/.test(callKey) && /[A-Z]/.test(callKey));

  $effect(() => {
    const partial = callKey;
    logVersion;
    const timer = setTimeout(async () => {
      try {
        const m = await api.scpLookup(partial);
        if (partial === untrack(() => callKey)) scp = m;
      } catch {
        scp = null;
      }
    }, 60);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const target = callKey;
    qrz = null;
    qrzError = "";
    if (!qrzEnabled || !plausible) return;
    const timer = setTimeout(async () => {
      try {
        const info = await api.qrzLookup(target);
        if (target !== untrack(() => callKey)) return;
        qrz = info;
        if (!info) qrzError = "not on QRZ.com";
      } catch (e) {
        if (target === untrack(() => callKey)) qrzError = errorText(e);
      }
      // Soon after typing stops: QRZ.com itself takes most of a second to answer.
    }, 200);
    return () => clearTimeout(timer);
  });

  function pick(c: string) {
    call = c;
    callInput?.focus();
  }

  function useGrid(grid: string) {
    rcvdLoc = grid.toUpperCase().slice(0, 6);
    locInput?.focus();
  }

  function openQrz(e: MouseEvent) {
    e.preventDefault();
    openUrl(`https://www.qrz.com/db/${encodeURIComponent(callKey)}`);
  }

  /** The bands on the strip: the usual HF and 6m ones, plus any other in use. */
  const STRIP = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];
  let stripBands = $derived(
    general
      ? contest.bands.filter((b) => STRIP.includes(b) || b === band)
      : contest.bands,
  );

  // ── What's been worked on each band, for the marks under the band buttons ──────────────

  const CLASSES = [
    ["PH", "Phone"],
    ["CW", "CW"],
    ["DG", "Data"],
  ] as const;
  type Mark = "c" | "w" | "cc" | "cw" | "";
  /** This call's earlier contacts by band and mode class, and its country's (from the check). */
  let stationNeed = $derived.by(() => {
    const m = new Map<string, Need>();
    if (!callKey) return m;
    for (const q of check?.previous ?? []) {
      const k = `${q.band}|${modeClass(q.mode)}`;
      if (m.get(k) !== "confirmed") m.set(k, isConfirmed(q) ? "confirmed" : "worked");
    }
    // The same call in the database's other logs.
    for (const s of check?.elsewhere ?? []) {
      const k = `${s.band}|${s.class}`;
      if (m.get(k) !== "confirmed") m.set(k, s.need);
    }
    return m;
  });
  /** Its country on each band and mode class, in this log (from the check) and every other. */
  let countryNeed = $derived.by(() => {
    const m = new Map<string, Need>();
    const dx = callKey ? check?.dx : null;
    if (!dx) return m;
    for (const s of dx.slots) m.set(`${s.band}|${s.class}`, s.need);
    for (const [k, n] of countrySlots(needIndex(qsos), dx.country.dxcc)) if (m.get(k) !== "confirmed") m.set(k, n);
    return m;
  });
  const RANK: Record<Need, number> = { new: 0, worked: 1, confirmed: 2 };
  const best = (needs: Need[]): Need => needs.reduce<Need>((a, n) => (RANK[n] > RANK[a] ? n : a), "new");
  /** The country overall, on this band and in this mode class, across every log. */
  let dxNeed = $derived.by(() => {
    const all = [...countryNeed];
    const cls = modeClass(mode);
    return {
      any: best(all.map(([, n]) => n)),
      band: best(all.filter(([k]) => k.startsWith(`${band}|`)).map(([, n]) => n)),
      mode: best(all.filter(([k]) => k.endsWith(`|${cls}`)).map(([, n]) => n)),
    };
  });

  // ── The worked-before matrix: every band, phone, CW and data, for the call and its country ──────
  const MATRIX_KEY = "qsox.matrix";
  let showMatrix = $state((() => {
    try {
      return localStorage.getItem(MATRIX_KEY) === "1";
    } catch {
      return false;
    }
  })());
  $effect(() => {
    try {
      localStorage.setItem(MATRIX_KEY, showMatrix ? "1" : "0");
    } catch {
      // Not kept: lasts until the app closes.
    }
  });
  /** The strip's bands, and any other the call or its country has been worked on, in the log's order. */
  let matrixBands = $derived.by(() => {
    const used = new Set([...stationNeed.keys(), ...countryNeed.keys()].map((k) => k.split("|")[0]));
    return contest.bands.filter((b) => stripBands.includes(b) || used.has(b));
  });
  /** A cell: what it shows, and what it says when pointed at. */
  function matrixCell(b: string, c: string): { mark: Mark; text: string; title: string } {
    const mark = markOf(b, c);
    const st = stationNeed.get(`${b}|${c}`);
    const ct = countryNeed.get(`${b}|${c}`);
    const country = check?.dx?.country.country ?? "Its country";
    const title = [
      wholeCall ? (st ? `${callKey} ${st}` : `${callKey} not worked`) : "",
      ct ? `${country} ${ct}` : `${country} not worked: a new slot`,
    ]
      .filter(Boolean)
      .join("\n");
    const text = mark === "c" ? "✓" : mark === "w" ? "W" : mark === "cc" ? "✓" : mark === "cw" ? "w" : "·";
    return { mark, text, title };
  }
  /** A band and mode class's mark: the station worked or confirmed (bold), else its country (faint). */
  function markOf(b: string, c: string): Mark {
    const st = stationNeed.get(`${b}|${c}`);
    if (st === "confirmed") return "c";
    if (st === "worked") return "w";
    const ct = countryNeed.get(`${b}|${c}`);
    return ct === "confirmed" ? "cc" : ct === "worked" ? "cw" : "";
  }
  /** Whether what's typed is a station's call (SV2AOB), not just a prefix on the way to one (SV2): only then is "the call
   * not worked" worth saying. A call is a prefix's digit followed by letters, in any part of a portable one. */
  let wholeCall = $derived(callKey.split("/").some((part) => /\d[A-Z]+$/.test(part)));
  /** What a band button says when pointed at: going there, and how the call and its country stand on it. */
  function bandTitle(b: string): string {
    const go = rigDriven ? `Tune the radio to ${b}` : `Go to ${b}`;
    if (!callKey || !general) return go;
    // A prefix says nothing of any one station: just its country, which is what it does tell.
    if (!wholeCall && !check?.dx) return go;
    const parts = CLASSES.map(([c, name]) => {
      const st = stationNeed.get(`${b}|${c}`);
      const ct = countryNeed.get(`${b}|${c}`);
      const who = st ? `${callKey} ${st}` : `${callKey} not worked`;
      const country = check?.dx ? `${check.dx.country.country} ${ct ?? "not worked"}` : "";
      if (!wholeCall) return `${name}: ${country}`;
      return `${name}: ${who}${country ? `, ${country}` : ""}`;
    });
    return `${go}\n${parts.join("\n")}`;
  }

  /** What the keyer is doing (sending, recording, CQ repeat), shown at the end of the status line. */
  let keyerState = $state<{ kind: "rec" | "tx" | "repeat" | "note"; text: string } | null>(null);
  /** The keyboard's tips, behind the ? by Call. */
  let keyHints = $derived(
    (general
      ? "Space moves between call and report fields · Tab also reaches name, comment and the Log button"
      : defaultRst
        ? "Space goes from the call to what's received, past the reports (59 / 599 already in) · Tab stops at every field and the Log button"
        : "Space or Tab moves between fields · Tab also reaches the Log button") + " · Enter logs · Esc stops sending · Alt+W wipes · Alt+arrows change band and mode" +
      (general ? "" : " · Ctrl+M: ESM, Enter sends the next message, as in N1MM+ · Insert or ; sends his call and the exchange (F5 + F2) · ' sends TU and logs · = repeats the last message · Alt+Enter logs without sending (with ESM)"),
  );

  function openQrzPage() {
    if (callKey) openUrl(`https://www.qrz.com/db/${encodeURIComponent(callKey)}`);
  }

  /** Stop the voice keyer, and any CQ repeat with it. */
  function stopSending() {
    api.keyerStop().catch(() => {});
  }

  /** Spot It: the spot box, with the call, the radio's frequency and a comment to start from (the entry line's,
   * or the mode), to see and change before it goes to everyone on the cluster. */
  let canSpot = $derived(plausible && !!onspotbox);
  /** Spot the call on the entry line (the Spot button, or Alt+P): false if there's no call to spot. */
  export function spotIt(): boolean {
    if (!canSpot) return false;
    onspotbox?.({
      call: callKey,
      freq: rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null,
      comment: comment.trim() || mode,
      mode,
      // The park the station's at, when the entry line has it (a park spot clicked, or found in the spots).
      reference: huntPark && huntFor === callKey ? huntPark.reference : "",
    });
    return true;
  }

  /** Go to a band; false if it can't be changed here (the radio sets it, or the log doesn't offer it). */
  export function chooseBand(b: string): boolean {
    if (rigDriven || !contest.bands.includes(b)) return false;
    band = b;
    return true;
  }

  export function focusCall() {
    callInput?.focus();
  }

  /** Whether the entry line is in CW, for the keyer settings to open on the CW messages. */
  export function inCw(): boolean {
    return modeClass(mode) === "CW";
  }

  /**
   * Work a DX cluster spot: fill in the call and, unless the radio sets them,
   * the spot's band and any mode its comment names (e.g. "FT8 -12dB").
   */
  export function useSpot(spotCall: string, spotBand: string | null, comment = "") {
    call = spotCall.toUpperCase();
    if (!rigDriven) {
      if (spotBand && contest.bands.includes(spotBand)) band = spotBand;
      const named = contest.general ? namedMode(comment) : null;
      if (named && contest.modes.includes(named)) mode = named;
    }
    callInput?.focus();
  }

  /** A spot clicked on the band spectrum: tune the radio to it (where it can) and work it. */
  /** Work a spot: tune to it and fill in the call; `park` is the activator's park, put in Park in a park log. */
  export async function workSpot(s: Spot, park = "", parkName = "") {
    // The spot's mode, from its comment, frequency or the band plan.
    const m = general && s.band ? spotMode(s.band, s.freq_khz, s.comment) : null;
    const wanted = m && contest.modes.includes(m) ? m : null;
    const following = rigDriven;
    // The radio first, so nothing on the screen can hold up the tune. A radio that won't is said, not passed over.
    const tuning = api.rigTune(s.freq_khz * 1000, wanted).catch((e) => {
      error = `Couldn't tune the radio to ${s.freq_khz.toFixed(1)}: ${errorText(e)}`;
      return false;
    });
    useSpot(s.call, s.band, s.comment);
    if (park && contest.number_rules === "pota") rcvdExch = park;
    else if (park) {
      // Any other log: the park goes with the contact, for the hunter awards.
      huntPark = { reference: park, name: parkName };
      huntFor = s.call.trim().toUpperCase();
    }
    // Not following a radio: the entry line takes the spot's mode now.
    if (wanted && !following) mode = wanted;
    // Following a radio that was tuned: take the mode too, as the radio reports
    // only "data" for FT8, FT4 and the like. One that can't be tuned keeps its own.
    if (wanted && following && (await tuning)) mode = wanted;
  }

  /** The call (and grid) last put in from WSJT-X or JTDX, so the next one there replaces it, but not a call typed here. */
  let fromDigital = { call: "", grid: "" };
  /** A station chosen in WSJT-X or JTDX (a call clicked there): it goes in the Call box, with its grid if it sent one,
   * so its heading and details show at once. A different call typed here is left alone. */
  export function useDigitalCall(chosen: string, grid: string) {
    const typed = call.trim().toUpperCase();
    if (!chosen || (typed && typed !== fromDigital.call)) return;
    call = chosen.toUpperCase();
    if (grid && (!rcvdLoc.trim() || rcvdLoc.trim().toUpperCase() === fromDigital.grid.toUpperCase())) rcvdLoc = grid;
    fromDigital = { call: call, grid };
  }

  export function clear() {
    fromDigital = { call: "", grid: "" };
    huntPark = null;
    huntFor = "";
    spotOffer = null;
    exchSent = false;
    sentCall = "";
    call = "";
    scp = null;
    rcvdRst = defaultRst;
    sentRst = defaultRst;
    rcvdNr = "";
    rcvdExch = "";
    sentExch = "";
    rcvdLoc = "";
    name = "";
    comment = "";
    error = "";
    untrack(() => callInput?.focus());
  }

  /** A call that doesn't look like one (VK5IRJIBBERISH): asked about once, as on a phone, then logged as it is if
   * Enter is pressed again (a special one). */
  let oddAsked = "";
  function oddCall(): boolean {
    const c = call.trim().toUpperCase();
    if (looksLikeCall(c) || oddAsked === c) return false;
    oddAsked = c;
    error = `${c} doesn't look like a call. Check it, or press Enter again to log it as it is.`;
    callInput?.focus();
    return true;
  }

  async function submit() {
    if (busy || !call.trim()) return;
    if (oddCall()) return;
    if (rstProblem) {
      (sentProblem ? rstSentInput : rstInput)?.focus();
      return;
    }
    if (manualTime && !parseDateTimeText(timeText)) {
      error = `Time must be YYYY-MM-DD HH:MM (${zoneLabel()}).`;
      return;
    }
    busy = true;
    try {
      await onlog(input(true));
      clear();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function fieldOrder(): HTMLInputElement[] {
    if (general) {
      return [callInput, rstSentInput, rstInput, nameInput, commentInput].filter(
        (x): x is HTMLInputElement => !!x,
      );
    }
    return [
      callInput,
      hasRst ? rstSentInput : undefined,
      hasRst ? rstInput : undefined,
      hasNr ? nrInput : undefined,
      hasText ? sentExchInput : undefined,
      hasExch || hasText ? exchInput : undefined,
      hasLoc ? locInput : undefined,
    ].filter((x): x is HTMLInputElement => !!x);
  }

  /** Where Space goes: in a contest, past the report fields while they hold the usual report (59, 599), as in
   * N1MM+, from the call straight to what's received. Tab still stops at them. */
  function spaceOrder(): HTMLInputElement[] {
    const all = fieldOrder();
    if (general || !defaultRst) return all;
    return all.filter((x) => x !== rstSentInput && x !== rstInput);
  }

  function step<T>(list: T[], cur: T, dir: number): T {
    const i = list.indexOf(cur);
    return list[(i + dir + list.length) % list.length];
  }

  // ---- ESM, Enter sends messages (Ctrl+M on the keyer bar), as in N1MM+: see lib/esm.ts. ----
  let cwMode = $derived(modeClass(mode) === "CW");
  let phoneMode = $derived(modeClass(mode) === "PH");
  /** ESM is on for the mode in use, in a contest log with the keyer bar. */
  let esmOn = $derived(!general && !!keyer && (cwMode ? !!keyer.esm_cw : phoneMode ? !!keyer.esm_phone : false));
  // The call cleared: a new contact, the exchange not sent to it.
  $effect(() => {
    if (!callKey) untrack(() => ((exchSent = false), (sentCall = "")));
  });
  /** The boxes for what comes back: the exchange fields after the call, without the reports when they hold the
   * usual one. */
  let exchFields = $derived.by(() => {
    void [hasNr, hasExch, hasText, hasLoc, nrInput, exchInput, sentExchInput, locInput];
    return spaceOrder().filter((x) => x !== callInput && x !== sentExchInput);
  });
  /** What came back is all there, and the contest doesn't call it invalid. */
  let exchValid = $derived(
    exchFields.length > 0 &&
      [hasNr ? rcvdNr : null, hasExch || hasText ? rcvdExch : null, hasLoc ? rcvdLoc : null].every((v) => v == null || !!v.trim()) &&
      !rstProblem &&
      !check?.result.invalid,
  );
  let esmNext = $derived<EsmAction | null>(
    esmOn && keySet
      ? esmAction({ set: keySet, callEmpty: !callKey, exchValid, exchSent, callChanged: exchSent && !!sentCall && sentCall !== callKey })
      : null,
  );

  /** The keyer bar says a key went out: F2 with a call on the line is the exchange sent. */
  function keySent(_set: KeySet, key: number) {
    if (key === 1 && callKey) {
      exchSent = true;
      sentCall = callKey;
    }
  }

  function focusExchange() {
    const next = exchFields.find((x) => !x.value.trim()) ?? exchFields[0];
    next?.focus();
    next?.select();
  }

  async function esmEnter() {
    const a = esmNext;
    if (!a || !keyerBar) return submit();
    // Not the TU for a call that's about to be asked about.
    if (a.log && oddCall()) return;
    await keyerBar.sendKeys(a.set, a.keys, a.callFirst);
    if (a.sendsExch && callKey) {
      exchSent = true;
      sentCall = callKey;
    }
    if (a.focus === "exchange") focusExchange();
    else if (a.focus === "call") callInput?.focus();
    if (a.log) await submit();
  }

  /** Insert (or ;): his call and the exchange, F5 + F2, as in N1MM+, ESM on or not. */
  async function sendCallAndExch() {
    if (!keyerBar || !keySet || !callKey) return;
    await keyerBar.sendKeys(keySet, [4, 1]);
    exchSent = true;
    sentCall = callKey;
    focusExchange();
  }

  /** ' : the TU (F3, with a corrected call first) and log, as in N1MM+. */
  async function tuAndLog() {
    if (!callKey || oddCall()) return;
    if (keyerBar && keySet) await keyerBar.sendKeys(keySet, [2], exchSent && !!sentCall && sentCall !== callKey);
    await submit();
  }

  function onkeydown(e: KeyboardEvent) {
    const inField = fieldOrder().includes(e.target as HTMLInputElement);
    const keyed = !general && !!keyer && (cwMode || phoneMode);
    if (e.key === "Enter" && e.altKey) {
      // Alt+Enter: with ESM, log without sending; without it, the TU and log (N1MM+).
      e.preventDefault();
      if (esmOn) submit();
      else if (keyed) tuAndLog();
      else submit();
    } else if (e.key === "Enter" && esmOn && e.target !== logButton) {
      e.preventDefault();
      esmEnter();
    } else if (keyed && inField && (e.key === "Insert" || e.key === ";")) {
      e.preventDefault();
      sendCallAndExch();
    } else if (keyed && inField && e.key === "'") {
      e.preventDefault();
      tuAndLog();
    } else if (keyed && inField && e.key === "=") {
      // = : the last message again, as in N1MM+.
      e.preventDefault();
      keyerBar?.repeatLast();
    } else if (e.key === "Enter") {
      e.preventDefault();
      submit();
    } else if (e.key === "Escape") {
      // Esc stops sending (the keyer bar does that) and leaves what's typed: Alt+W or Wipe clears, as in N1MM+.
      e.preventDefault();
    } else if ((e.altKey || e.ctrlKey) && !e.metaKey && e.code === "KeyW") {
      e.preventDefault();
      clear();
    } else if (
      e.key === " " &&
      fieldOrder().includes(e.target as HTMLInputElement) &&
      // Names, places and comments have spaces in them.
      !(e.target as HTMLInputElement).dataset.text
    ) {
      e.preventDefault();
      const order = spaceOrder();
      // From a report field (reached with Tab), on to the next field Space stops at.
      const from = e.target as HTMLInputElement;
      const next = order.includes(from) ? step(order, from, 1) : (fieldOrder().slice(fieldOrder().indexOf(from) + 1).find((x) => order.includes(x)) ?? order[0]);
      next.focus();
      next.select();
    } else if (e.key === "Tab" && !e.altKey && !e.ctrlKey && !e.metaKey) {
      // Tab / Shift+Tab cycle the same fields as Space, including the text ones,
      // plus the Log button (skipped while it is disabled, as it can't take focus).
      const stops: HTMLElement[] = [...fieldOrder()];
      if (logButton && !logButton.disabled) stops.push(logButton);
      if (stops.includes(e.target as HTMLElement)) {
        e.preventDefault();
        const next = step(stops, e.target as HTMLElement, e.shiftKey ? -1 : 1);
        next.focus();
        if (next instanceof HTMLInputElement) next.select();
      }
    } else if (e.altKey && !rigDriven && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      band = step(contest.bands, band, e.key === "ArrowUp" ? 1 : -1);
    } else if (e.altKey && !rigDriven && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      mode = step(contest.modes, mode, e.key === "ArrowRight" ? 1 : -1);
    }
  }

  const CLASS_NAME = { PH: "phone", CW: "CW", DG: "data" };

  function needClass(n: Need) {
    return n === "confirmed" ? "ok" : "warn";
  }

  /** E.g. "Confirmed · 20m worked, not confirmed". */
  function needText(dx: { any: Need; band: Need; mode: Need }): string {
    const word = (n: Need) => (n === "confirmed" ? "confirmed" : "worked, not confirmed");
    const parts = [`Country ${word(dx.any)}`];
    if (dx.band !== "new" && dx.band !== dx.any) parts.push(`${band} ${word(dx.band)}`);
    if (dx.mode !== "new" && dx.mode !== dx.any) parts.push(`${CLASS_NAME[modeClass(mode)]} ${word(dx.mode)}`);
    return parts.join(" · ");
  }

  let sentText = $derived(
    [
      hasRst ? sentRst || defaultRst : "",
      hasNr ? check?.sent_nr : "",
      hasExch ? setup.sent_number : "",
      hasText ? sentExch : "",
      hasLoc ? setup.station.locator.toUpperCase() : "",
    ]
      .filter(Boolean)
      .join(" "),
  );
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="entry" class:steady={!!keyer} role="group" aria-label="QSO entry" {onkeydown}>
  <div class="workarea">
  <div class="bandstrip" role="group" aria-label="Band">
    {#each stripBands as b (b)}
      <button
        class:here={b === band}
        aria-pressed={b === band}
        title={bandTitle(b)}
        tabindex="-1"
        onclick={() => (ongoband ? ongoband(b) : chooseBand(b))}
      >
        <span class="bname">{b.replace(/m$/, "")}</span>
        {#if general}
          <!-- Phone, CW and Data: the call (bold) or its country (faint), worked or confirmed. -->
          <span class="marks" aria-hidden="true">
            {#each CLASSES as [c] (c)}<i class="m-{markOf(b, c) || 'none'}" class:cur={c === modeClass(mode)}></i>{/each}
          </span>
        {/if}
      </button>
    {/each}
    <span class="rowend">
      {#if bandLock && lockNow < bandLock.until}
        {@const left = Math.ceil((bandLock.until - lockNow) / 60_000)}
        <span
          class="bandlock"
          class:bad={band !== bandLock.band}
          role="status"
          title="Multi-operator, single transmitter: the station stays on a band 10 minutes from its first contact there. {band !== bandLock.band ? `A contact on ${band} now breaks the rule (the contest's multiplier station aside).` : ''}"
        >
          {band !== bandLock.band ? `Too soon: ${left} min more on ${bandLock.band}` : `${bandLock.band} ${left} min`}
        </span>
      {/if}
      {#if operators.length}
        <select
          class="oppick mono"
          bind:value={operator}
          aria-label="Operator"
          title="Who's at the radio: logged with each contact, and shown in the log's Op column. The list is the operators in the log setup."
        >
          <option value="">Op: {setup.station.callsign || "station"}</option>
          {#each operators as o (o)}<option value={o}>Op: {o}</option>{/each}
        </select>
      {/if}
      {#if !rigDriven}
        <select class="modepick" value={mode} onchange={(e) => (mode = e.currentTarget.value)} aria-label="Mode" title="The mode logged (the radio sets it when it's connected and followed)">
          {#each contest.modes as m (m)}<option value={m}>{m}</option>{/each}
        </select>
        <button
          class="clockbtn"
          class:on={manualTime}
          aria-pressed={manualTime}
          onclick={() => {
            manualTime = !manualTime;
            if (manualTime) timeText = dateTimeText(new Date().toISOString());
          }}
          title={manualTime ? "Logging at the time typed: click to go back to now" : "Log at a time you type (for a contact made earlier); otherwise each contact is logged at the time you press Enter"}
          aria-label="Enter the time"
        >
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></svg>
        </button>
        {#if manualTime}
          <input class="mono time" bind:value={timeText} title="QSO time, {zoneLabel()} (YYYY-MM-DD HH:MM)" aria-label="QSO time" />
          {#if futureTime}<span class="warn">In the future</span>{/if}
        {/if}
      {/if}
      {#if rig.connected && !followRig}
        <label class="check" title="Take the band, mode and frequency from the radio"><input type="checkbox" bind:checked={followRig} /> Follow radio</label>
      {/if}
    </span>
    {#if general}
      <span class="bandkey" title="Under each band, Phone · CW · Data, across every log in your database. Bold: this call worked (amber) or confirmed (green) there. Faint: its country worked or confirmed there. The mode you're on is taller.">
        <i class="m-w"></i>call <i class="m-c"></i>cfm <i class="m-cw"></i>country
      </span>
      <button
        class="matrixbtn"
        class:on={showMatrix}
        aria-pressed={showMatrix}
        tabindex="-1"
        onclick={() => (showMatrix = !showMatrix)}
        title="Worked before: a table of every band by phone, CW and data for the call you type and its country"
      >Worked before</button>
    {/if}
  </div>
  {#if general && showMatrix && callKey && check?.dx}
    <table class="matrix" aria-label="Worked before, by band and mode">
      <thead>
        <tr>
          <th>{wholeCall ? callKey : check.dx.country.country}</th>
          {#each matrixBands as b (b)}
            <th class:here={b === band}>
              <button tabindex="-1" onclick={() => (ongoband ? ongoband(b) : chooseBand(b))} title={bandTitle(b)}>{b.replace(/m$/, "")}</button>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each CLASSES as [c, name] (c)}
          <tr class:here={c === modeClass(mode)}>
            <th>{name}</th>
            {#each matrixBands as b (b)}
              {@const cell = matrixCell(b, c)}
              <td class="m-{cell.mark || 'none'}" class:here={b === band} title={cell.title}>{cell.text}</td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <div class="workmain">
  <div class="fields">
    <label class="call" class:pileup={pota}>
      <span>Call<span class="keyhint" title={keyHints} aria-label="Keyboard: {keyHints}">?</span></span>
      <input
        class="mono"
        bind:this={callInput}
        bind:value={call}
        oninput={(e) => upper(e.currentTarget, (v) => (call = v))}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    {#if hasRst}
      <label class="rst">
        RST sent
        <input
          class="mono"
          class:invalid={!!sentProblem}
          bind:this={rstSentInput}
          bind:value={sentRst}
          onfocus={(e) => fillReport(e.currentTarget, "sent")}
          placeholder={defaultRst}
          maxlength={rstLength}
          autocomplete="off"
          title={sentProblem ? `RST sent ${sentProblem}` : ""}
        />
      </label>
      <label class="rst">
        RST rcvd
        <input
          class="mono"
          class:invalid={!!rcvdProblem}
          bind:this={rstInput}
          bind:value={rcvdRst}
          onfocus={(e) => fillReport(e.currentTarget, "rcvd")}
          placeholder={defaultRst}
          maxlength={rstLength}
          autocomplete="off"
          title={rcvdProblem ? `RST rcvd ${rcvdProblem}` : ""}
        />
      </label>
    {/if}
    {#if !general}
      <label class="sent">
        Sent
        <input
          class="mono"
          value={sentText}
          readonly
          tabindex="-1"
          style:width="{Math.max(8, sentText.length + 2)}ch"
        />
      </label>
      {#if isRover(contest, setup)}
        <button
          class="move"
          tabindex="-1"
          onclick={onmove}
          title="You've moved: choose the {contest.number_list?.item ?? contest.number_label} you send from now on"
        >
          Moved…
        </button>
      {/if}
    {/if}
    {#if hasNr}
      <label class="nr">
        Nr rcvd
        <input class="mono" bind:this={nrInput} bind:value={rcvdNr} inputmode="numeric" autocomplete="off" />
      </label>
    {/if}
    {#if hasText}
      <label class="text">
        {contest.number_label} sent
        <input class="mono" bind:this={sentExchInput} bind:value={sentExch} data-text="1" autocomplete="off" />
      </label>
      <label class="text">
        {contest.number_label}
        <input class="mono" bind:this={exchInput} bind:value={rcvdExch} data-text="1" autocomplete="off" />
      </label>
    {/if}
    {#if hasExch && contest.number_rules === "sota"}
      <label class="sent" title="Your summit, from the log setup: every contact carries it (MY_SOTA_REF)">
        My summit
        <input
          class="mono"
          value={setup.sent_number}
          readonly
          tabindex="-1"
          style:width="{Math.max(8, setup.sent_number.length + 2)}ch"
        />
      </label>
    {/if}
    {#if hasExch}
      <label
        class="nr"
        class:coded
        class:wide={["sweepstakes", "field_day", "cwt", "naqp", "alara", "pota", "sota", "cq_ww_rtty"].includes(contest.number_rules)}
        title={contest.number_rules === "pota"
          ? "The other station's park, for a park-to-park contact: AU-1961 (POTA), VKFF-0195 (WWFF), AUS-0133 (AUSParks), or more than one, with commas. Leave it empty for a hunter."
          : contest.number_rules === "sota"
            ? "The other station's summit, for a summit-to-summit contact: association/region-number, like W4C/CM-001. Leave it empty for a chaser."
            : undefined}
      >
        {contest.number_rules === "sota" ? "Their summit" : contest.number_label}
        <input
          class="mono"
          bind:this={exchInput}
          bind:value={rcvdExch}
          oninput={(e) => (coded || structured) && upper(e.currentTarget, (v) => (rcvdExch = v))}
          data-text={["sweepstakes", "field_day", "cwt", "naqp", "alara", "cq_ww_rtty", "name"].includes(contest.number_rules) ? "1" : undefined}
          onkeydown={(e) => exchSuggest?.key(e)}
          onfocus={() => (exchFocused = true)}
          onblur={() => (exchFocused = false)}
          placeholder={check?.known_exch ?? exchHint[contest.number_rules] ?? ""}
          inputmode={coded || structured ? "text" : "numeric"}
          autocomplete="off"
          spellcheck="false"
        />
        {#if coded}
          <CodeSuggest
            bind:this={exchSuggest}
            {contest}
            typed={rcvdExch}
            open={exchFocused}
            onpick={(code) => (rcvdExch = code)}
          />
        {/if}
      </label>
    {/if}
    {#if hasLoc}
      <label class="loc">
        Locator
        <input
          class="mono"
          bind:this={locInput}
          bind:value={rcvdLoc}
          maxlength="10"
          placeholder={check?.known_locator ?? ""}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
    {/if}
    {#if general}
      <label class="text name">
        Name
        <input bind:this={nameInput} bind:value={name} placeholder={knownName} data-text="1" autocomplete="off" />
      </label>
      <label class="power" title="Your power in watts (5, 0.5, 100): kept with each contact (ADIF TX_PWR), and from one contact to the next">
        Power
        <input class="mono" class:bad={!!power.trim() && !watts} bind:value={power} placeholder="W" inputmode="decimal" autocomplete="off" />
      </label>
      <label class="text comment">
        Comment
        <input bind:this={commentInput} bind:value={comment} data-text="1" autocomplete="off" />
      </label>
    {/if}
    <button class="primary log" class:esm={!!esmNext?.log && !!call.trim()} bind:this={logButton} onclick={submit} disabled={busy || !call.trim()}>Log ⏎</button>
  </div>

  <div class="status">
    {#if error}
      <span class="bad">{error}</span>
    {:else if rstProblem}
      <span class="bad">{rstProblem}</span>
    {:else if general && call.trim() && check}
      {@const dx = check.dx}
      {#if pota && check.result.dupe}
        <!-- A park activation counts each station once per band and mode on a UTC day. -->
        <span class="bad strong">DUPE</span>
        {#if check.result.next_ok}<Countdown at={check.result.next_ok} mode="until" />{/if}
      {/if}
      {#if pota && theirParks.length}
        <span class="country" title="The other station's park, for park-to-park">
          {theirParks.map((p) => (p.name ? `${p.reference} ${p.name}` : p.reference)).join(" · ")}
        </span>
      {/if}
      {#if pota && check.result.warning}<span class="warn">{check.result.warning}</span>{/if}
      {#if pota && rcvdExch.trim()}
        <TwinHint value={rcvdExch} onadd={(r) => (rcvdExch = [...parkRefs(rcvdExch), r].join(","))} />
      {/if}
      {#if spotOffer && spotOffer.call === callKey && !(huntPark && huntFor === callKey)}
        <button
          class="spotoffer"
          tabindex="-1"
          onmousedown={(e) => e.preventDefault()}
          onclick={takeOffer}
          title="Spotted on {spotOffer.band || 'another band'}, not {band}: they may have moved on. Click to log it with this contact."
        >
          Spotted at {spotOffer.park}{spotOffer.name ? ` · ${spotOffer.name}` : ""} on {spotOffer.band || "another band"}: use it?
        </button>
      {/if}
      {#if huntPark && huntFor === callKey}
        <span
          class="huntpark"
          title={(huntPark.spotted ? `${huntPark.spotted}. ` : "") + "Logged with the contact, for the POTA, WWFF and AUSParks hunter awards"}
        >
          Park {huntPark.reference}{huntPark.name ? ` · ${huntPark.name}` : ""}{huntPark.spotted ? " (from spots)" : ""}
          <button tabindex="-1" onclick={() => (huntPark = null)} aria-label="Not from this park">✕</button>
        </span>
      {/if}
      {#if dx}
        {@const c = dx.country}
        <span class="country">{c.country}</span>
        <span class="muted">{[c.cont, c.cqz ? `CQ ${c.cqz}` : "", c.ituz ? `ITU ${c.ituz}` : ""].filter(Boolean).join(" · ")}</span>
        {#if dxNeed.any === "new"}
          <span class="mult strong">NEW COUNTRY</span>
        {:else}
          {#if dxNeed.band === "new"}<span class="mult strong">NEW BAND</span>{/if}
          {#if dxNeed.mode === "new"}<span class="mult strong">NEW MODE</span>{/if}
          <span class={needClass(dxNeed.any)}>{needText(dxNeed)}</span>
        {/if}
      {:else if plausible}
        <span class="muted">Country not known: download the country file in Settings.</span>
      {/if}
      {#if check.call_note}
        <span class="callnote" title="Your note about this station, for every contact with it: change it in any of its contacts (double-click it in the log)"
          >📝 {check.call_note}</span
        >
      {/if}
      {#if check.previous.length}
        <span class="muted">· worked {check.previous.length}× before</span>
      {/if}
    {:else if call.trim() && check}
      {@const r = check.result}
      {#if r.invalid}
        <span class="bad">✗ {r.invalid}</span>
      {:else if r.dupe}
        <span class="bad strong">DUPE</span>
        {#if r.next_ok}
          <Countdown at={r.next_ok} mode="until" />
        {:else}
          <span>already worked on this {contest.rework.per.includes("band") ? "band and " : ""}mode</span>
        {/if}
      {:else}
        <span class="ok strong">OK</span>
        <span>{r.points.toFixed(r.points % 1 ? 1 : 0)} pts</span>
        {#if r.distance_km != null}<span>{r.distance_km.toFixed(0)} km</span>{/if}
        {#if r.new_mult}<span class="mult">NEW MULT {r.mult}</span>{/if}
        {#if exchMeaning}<span class="country">{exchMeaning}</span>{/if}
        {#if r.warning}<span class="warn">{r.warning}</span>{/if}
      {/if}
    {:else if contest.number_list_error}
      <span class="warn" title={contest.number_list_error}
        >{contest.number_label} codes can't be checked: {contest.number_list_error}</span
      >
    {/if}
    {#if keyerState}
      <span class="kstate {keyerState.kind}">
        {#if keyerState.kind === "tx"}<b class="tx">TX</b>{/if}{keyerState.text}
        {#if keyerState.kind === "rec"}<LevelMeter />{/if}
      </span>
    {/if}
  </div>

  {#snippet entryTools()}
    {#if keyer}
      <button class="tool" tabindex="-1" onclick={stopSending} title="Stop sending (voice or CW) and any CQ repeat (Esc): what's typed stays">Stop</button>
    {/if}
    <button class="tool" tabindex="-1" onclick={clear} title="Clear the call and fields (Alt+W or Ctrl+W)">Wipe</button>
    <button class="tool" tabindex="-1" onclick={() => onedit?.()} disabled={!onedit} title="Edit the most recent contact">Edit</button>
    <button class="tool" tabindex="-1" onclick={openQrzPage} disabled={!plausible} title="Look the call up on QRZ.com">QRZ</button>
    <button
      class="tool"
      tabindex="-1"
      onclick={spotIt}
      disabled={!canSpot}
      title={canSpot ? `Spot ${callKey} to the DX cluster (Alt+P): see the spot and add a comment, then Enter` : "Needs a callsign"}
    >
      Spot
    </button>
  {/snippet}

  {#if keyer}
    <KeyerBar
      config={keyer}
      phone={modeClass(mode) === "PH"}
      cw={modeClass(mode) === "CW"}
      macros={{
        mycall: setup.station.callsign.toUpperCase(),
        call: callKey,
        nr: check?.sent_nr ?? "",
        exch: sentText,
        // AU-1961 goes out as AU 1961.
        park: pota ? parkRefs(setup.sent_number).map((r) => r.replace("-", " ")).join(" ") : "",
      }}
      call={callKey}
      freqHz={rig.connected ? rig.freq_hz : null}
      onchange={onkeyerchange}
      onsettings={onkeyersettings}
      tools={entryTools}
      bind:activity={keyerState}
      bind:keySet
      bind:this={keyerBar}
      esm={esmNext}
      onsent={keySent}
    />
  {:else}
    <div class="funcs" role="group" aria-label="Entry functions">{@render entryTools()}</div>
  {/if}

  {#if callKey && scp && !scp.exact && (scp.partial.length || scp.near.length)}
    <div class="scp mono" aria-label="Super Check Partial">
      {#each scp.partial as c (c)}
        <button tabindex="-1" class:worked={worked.has(c)} onclick={() => pick(c)} title={worked.has(c) ? "In log" : ""}>{c}</button>
      {/each}
      {#if scp.near.length}
        <span class="label" title="Calls one character different from what you typed">N+1</span>
        {#each scp.near as c (c)}
          <button tabindex="-1" class="near" class:worked={worked.has(c)} onclick={() => pick(c)}>{c}</button>
        {/each}
      {/if}
    </div>
  {/if}

  {#if plausible}
    <div class="qrz">
      {#if scp?.exact}<span class="ok" title="In MASTER.SCP or your log">✓ known call</span>{/if}
      {#if qrz}
        {@const place = [qrz.city, qrz.state, qrz.country].filter(Boolean).join(", ")}
        {#if qrz.name}<strong>{qrz.name}</strong>{/if}
        {#if place}<span>{place}</span>{/if}
        {#if qrz.grid}
          {#if hasLoc && !rcvdLoc.trim()}
            <button tabindex="-1" class="grid mono" onclick={() => useGrid(qrz!.grid)} title="Use this locator (QRZ.com home locator: check with the station)">
              {qrz.grid}
            </button>
          {:else}
            <span class="mono">{qrz.grid}</span>
          {/if}
        {/if}
      {:else if qrzError}
        <span class="muted">QRZ: {qrzError}</span>
      {:else if fromLog}
        <!-- Shown at once, until QRZ.com answers. -->
        {#if fromLog.name}<strong>{fromLog.name}</strong>{/if}
        {#if fromLog.qth}<span>{fromLog.qth}</span>{/if}
        <span class="muted">from your log</span>
      {/if}
      <a class="link" href="https://www.qrz.com/db/{callKey}" onclick={openQrz} tabindex="-1">QRZ.com ↗</a>
    </div>
  {/if}
  </div>
  </div>
</div>

<style>
  /* ESM: the next Enter logs, lit blue as the keys it sends are. */
  .log.esm {
    box-shadow: 0 0 10px 2px color-mix(in srgb, var(--cfm) 65%, transparent);
    border-color: var(--cfm);
  }
  .spotoffer {
    font-size: 0.8rem;
    padding: 1px 8px;
  }
  .huntpark {
    color: var(--ok);
    font-weight: 600;
  }
  .huntpark button {
    all: unset;
    cursor: pointer;
    margin-left: 4px;
    color: var(--muted);
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
  }
  /* The band strip down the left, with the entry rows beside it. */
  .workarea {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .workmain {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  /* The bands across the top: each a button with what's worked on it underneath. */
  .bandstrip {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
  }
  .bandstrip button {
    all: unset;
    box-sizing: border-box;
    min-width: 44px;
    padding: 2px 6px 3px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    border-radius: 6px;
    border: 1px solid var(--border);
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--muted);
    cursor: pointer;
  }
  .bname {
    line-height: 1.1;
  }
  .marks {
    display: flex;
    gap: 2px;
    align-items: flex-end;
    height: 6px;
  }
  .marks i,
  .bandkey i {
    display: inline-block;
    width: 8px;
    height: 4px;
    border-radius: 1px;
    background: color-mix(in srgb, var(--muted) 22%, transparent);
  }
  .marks i.cur {
    height: 6px;
  }
  .marks i.m-w,
  .bandkey i.m-w {
    background: var(--accent);
  }
  .marks i.m-c,
  .bandkey i.m-c {
    background: var(--ok);
  }
  .marks i.m-cw,
  .bandkey i.m-cw {
    background: color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .marks i.m-cc {
    background: color-mix(in srgb, var(--ok) 40%, transparent);
  }
  .bandkey {
    margin-left: 10px;
    font-size: 0.7rem;
    color: var(--muted);
    white-space: nowrap;
  }
  .matrixbtn {
    margin-left: 8px;
    font-size: 0.7rem;
    padding: 1px 6px;
  }
  .matrixbtn.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  /* The worked-before table: bold for the call, faint for its country, the band and mode you're on outlined. */
  .matrix {
    border-collapse: collapse;
    font-size: 0.75rem;
    margin: 2px 0 4px;
    text-align: center;
  }
  .matrix th,
  .matrix td {
    padding: 1px 5px;
    min-width: 1.8em;
  }
  .matrix thead th button {
    all: unset;
    cursor: pointer;
    font-weight: 700;
    color: var(--muted);
  }
  .matrix thead th.here button {
    color: var(--accent);
  }
  .matrix tbody th {
    text-align: left;
    font-weight: 600;
    color: var(--muted);
  }
  .matrix tbody tr.here th {
    color: var(--fg);
  }
  .matrix td {
    color: color-mix(in srgb, var(--muted) 55%, transparent);
    border-radius: 2px;
  }
  .matrix tr.here td.here {
    outline: 1px solid var(--accent);
  }
  .matrix td.m-w {
    color: var(--accent);
    font-weight: 800;
  }
  .matrix td.m-c {
    color: var(--ok);
    font-weight: 800;
  }
  .matrix td.m-cw {
    color: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  .matrix td.m-cc {
    color: color-mix(in srgb, var(--ok) 60%, transparent);
  }
  .bandkey i {
    margin: 0 2px 0 8px;
    vertical-align: middle;
  }
  .bandstrip button:hover,
  .bandstrip button:focus-visible {
    background: var(--hover);
    color: var(--fg);
  }
  .bandstrip button.here {
    border-color: var(--accent);
    color: var(--accent);
    box-shadow: 0 0 6px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  /* Quick buttons for what the keyboard does, as in N1MM. */
  /* The entry buttons: compact, at the end of the keyer's row (or a short row of their own with no keyer). */
  .funcs {
    display: flex;
    gap: 4px;
    justify-content: flex-end;
  }
  .tool {
    font-size: 0.78rem;
    padding: 3px 9px;
    white-space: nowrap;
  }
  .tool.armed {
    background: var(--bad);
    border-color: var(--bad);
    color: #fff;
  }
  /* The keyboard tips: a small ? by Call. */
  .keyhint {
    display: inline-grid;
    place-items: center;
    width: 14px;
    height: 14px;
    margin-left: 6px;
    border-radius: 50%;
    border: 1px solid var(--muted);
    color: var(--muted);
    font-size: 0.62rem;
    font-weight: 700;
    vertical-align: 1px;
    cursor: help;
  }
  /* What the keyer is doing, at the end of the status line. */
  .kstate {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    white-space: nowrap;
  }
  .kstate.repeat {
    color: var(--muted);
  }
  .kstate.rec {
    color: var(--bad);
    font-weight: 600;
  }
  .kstate.note {
    color: var(--warn);
  }
  .kstate .tx {
    padding: 0 6px;
    border-radius: 3px;
    background: var(--bad);
    color: var(--bg);
    font-weight: 700;
  }
  /* Mode and the time, at the end of the band row: only without radio control. */
  .rowend {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .modepick {
    font-size: 0.82rem;
    padding: 3px 6px;
  }
  .bandlock {
    font: 600 0.78rem ui-monospace, Menlo, monospace;
    padding: 2px 7px;
    border-radius: 4px;
    color: var(--warn);
    border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent);
    white-space: nowrap;
  }
  .bandlock.bad {
    color: var(--bad);
    border-color: var(--bad);
    background: color-mix(in srgb, var(--bad) 14%, transparent);
  }
  .oppick {
    font-size: 0.82rem;
    padding: 3px 6px;
    max-width: 9.5em;
  }
  .clockbtn {
    display: grid;
    place-items: center;
    padding: 4px 6px;
    color: var(--muted);
  }
  .clockbtn.on {
    color: var(--accent);
    border-color: var(--accent);
    box-shadow: 0 0 6px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: end;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    font-size: 0.85rem;
    color: var(--fg);
  }
  .fields input {
    font-size: 1.35rem;
    padding: 6px 8px;
  }
  /* A park activation's pile-up: a call big enough to read at a glance. */
  .call.pileup input {
    font-size: 1.6rem;
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .call input {
    width: 13ch;
  }
  .sent input {
    color: var(--muted);
  }
  label.coded {
    position: relative;
  }
  /* Room for the characters as well as the padding (16px) and border: "state" and a 6-character code show whole. */
  .nr input {
    width: calc(6ch + 20px);
  }
  .nr.wide input {
    width: calc(12ch + 20px);
  }
  .loc input {
    width: 11ch;
  }
  .fields input:focus {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .fields input.invalid {
    border-color: var(--bad);
  }
  .fields input.invalid:focus {
    outline: 2px solid var(--bad);
    outline-offset: -1px;
  }
  .rst input {
    width: 5.5ch;
  }
  .text input {
    width: 16ch;
  }
  /* Name and Comment share what the other fields leave, up to a sensible
     width, so the Log button always sits right beside Comment. Extra room in a
     wide window goes after it, not inside the row. */
  .name {
    flex: 1 1 10ch;
    min-width: 7ch;
    max-width: 18rem;
  }
  .name input {
    width: 100%;
  }
  .comment {
    flex: 2 1 12ch;
    min-width: 7ch;
    max-width: 40rem;
  }
  .comment input {
    width: 100%;
  }
  .country {
    font-weight: 700;
  }
  /* At the end of the band and mode row, clear of the entry fields. */
  .time {
    width: 19ch;
  }
  .log {
    height: 2.6rem;
  }
  .status {
    min-height: 1.4rem;
    display: flex;
    gap: 12px;
    align-items: center;
    font-size: 0.95rem;
  }
  .entry.steady .status {
    height: 1.4rem;
    white-space: nowrap;
    overflow: hidden;
  }
  .strong {
    font-weight: 700;
    letter-spacing: 0.05em;
  }
  .ok {
    color: var(--ok);
  }
  .bad {
    color: var(--bad);
  }
  .warn {
    color: var(--warn);
  }
  .mult {
    color: var(--accent);
    font-weight: 600;
  }
  .muted {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .scp {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    align-content: flex-start;
    max-height: 4.2rem;
    overflow: hidden;
  }
  .scp button,
  .qrz .grid {
    padding: 1px 6px;
    font-size: 0.9rem;
  }
  .scp button.near {
    color: var(--muted);
  }
  .scp button.worked {
    color: var(--accent);
    border-color: var(--accent);
  }
  .scp .label {
    font-size: 0.75rem;
    color: var(--muted);
    margin: 0 2px 0 8px;
  }
  .qrz {
    display: flex;
    gap: 12px;
    align-items: center;
    font-size: 0.9rem;
  }
  .qrz .link {
    margin-left: auto;
    color: var(--accent);
    font-size: 0.85rem;
  }
  .callnote {
    color: var(--accent);
    font-style: italic;
  }
  label.power input {
    width: 4.5em;
  }
  label.power input.bad {
    border-color: var(--bad);
  }
</style>
