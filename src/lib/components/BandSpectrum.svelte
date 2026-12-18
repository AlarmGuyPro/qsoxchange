<script lang="ts">
  import { api, errorText, hhmm, type QsoRow, type RbnHeard, type Spot, type SpotStatus } from "$lib/api";
  import { PLANS, spotMode, type Segment } from "$lib/bandplan";
  import { loadVerdictData, stationVerdict } from "$lib/verdict.svelte";
  import { verdictText, type Reason } from "$lib/verdict";
  import { theme as appTheme } from "$lib/theme.svelte";
  import SpotMenu from "./SpotMenu.svelte";
  import { postSpot } from "$lib/chatpost";
  import { fireworksNow, inSeason } from "$lib/festive";

  let {
    band,
    freqKhz,
    spots,
    qsos,
    onspot,
    selected = "",
    onclear,
    onlookup,
    chatOn = false,
    general = true,
    myCall = "",
    locator = "",
  }: {
    band: string;
    /** The radio's frequency, when it's connected. */
    freqKhz: number | null;
    /** Recent cluster spots, oldest first. */
    spots: Spot[];
    /** The whole log, to tell which spots are needed. */
    qsos: QsoRow[];
    onspot: (spot: Spot) => void;
    /** The call on the entry line: its spot is highlighted. */
    selected?: string;
    /** Clear the entry line, to take back a spot that was clicked. */
    onclear?: () => void;
    /** Look a station up: its details and where it is from you. */
    onlookup?: (spot: Spot) => void;
    /** The chat is on: spots can be posted in it. */
    chatOn?: boolean;
    /** An everyday log: the chase list and the awards count toward what a spot is worth, as in the DX cluster. */
    general?: boolean;
    myCall?: string;
    /** Your grid square, for the beam heading in each spot's tooltip. */
    locator?: string;
  } = $props();

  loadVerdictData();

  /** The right-click menu: which station, and where. */
  let menu = $state<{ spot: Spot; x: number; y: number } | null>(null);
  function openMenu(e: MouseEvent, s: Spot) {
    if (!onlookup) return;
    e.preventDefault();
    menu = { spot: s, x: e.clientX, y: e.clientY };
  }

  /** How long a spot stays on the strip. */
  const SHOW_MS = 30 * 60_000;
  /** Points across the trace. */
  const N = 300;

  let width = $state(800);

  /** Trace colours: the line and, as "r g b", its glow and fill. */
  // Each with a darker line for the light theme, where a bright one would vanish.
  const THEMES = [
    { id: "amber", name: "Amber", line: "#ffb347", rgb: "255 166 48", lightLine: "#c76a00", lightRgb: "199 106 0" },
    { id: "green", name: "Green", line: "#6dff9a", rgb: "60 255 120", lightLine: "#1c8a45", lightRgb: "28 138 69" },
    { id: "cyan", name: "Cyan", line: "#5ee9ff", rgb: "40 220 255", lightLine: "#08839c", lightRgb: "8 131 156" },
    { id: "blue", name: "Blue", line: "#7fa8ff", rgb: "80 140 255", lightLine: "#2f5fcc", lightRgb: "47 95 204" },
    { id: "white", name: "White", lightName: "Ink", line: "#eeeeee", rgb: "225 225 225", lightLine: "#3a3631", lightRgb: "58 54 49" },
  ];
  const THEME_KEY = "qsoxchange.spectrum.theme";
  const FALL_KEY = "qsoxchange.spectrum.waterfall";
  const SWEEP_KEY = "qsoxchange.spectrum.sweep";
  const HEIGHT_KEY = "qsoxchange.spectrum.height";
  const HEIGHT_MIN = 40;
  const HEIGHT_MAX = 260;
  const HEIGHT_DEFAULT = 120;
  /** The default before it was made taller: a height saved at it wasn't chosen, so it takes the new one. */
  const OLD_DEFAULT = 60;

  function load(key: string): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }
  function store(key: string, value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {
      // Not stored: lasts until the app closes.
    }
  }

  /** "accent" follows the app's colour (the hue bar); the others are fixed. Amber was the default before
   * there was one to follow, so a saved amber isn't a choice: it follows too. */
  const savedTheme = load(THEME_KEY);
  let themeId = $state(!savedTheme || savedTheme === "amber" ? "accent" : savedTheme);
  let theme = $derived(THEMES.find((t) => t.id === themeId) ?? THEMES[0]);

  /** The app's accent colour as "r g b", read from the page: it changes when the hue bar moves. */
  let accentRgb = $state("255 166 48");
  $effect(() => {
    const el = strip;
    if (!el) return;
    const probe = document.createElement("canvas").getContext("2d")!;
    const read = () => {
      const css = getComputedStyle(el).getPropertyValue("--accent").trim();
      if (!css) return;
      // The canvas turns any CSS colour (hsl, named, hex) into #rrggbb.
      probe.fillStyle = "#000";
      probe.fillStyle = css;
      const hex = String(probe.fillStyle);
      const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
      const rgb = m ? `${parseInt(m[1], 16)} ${parseInt(m[2], 16)} ${parseInt(m[3], 16)}` : accentRgb;
      if (rgb !== accentRgb) accentRgb = rgb;
    };
    read();
    const t = setInterval(read, 300);
    return () => clearInterval(t);
  });
  /** The trace colour as "r g b" and as a CSS colour, for the theme chosen and the app's light or dark. */
  let traceRgb = $derived(themeId === "accent" ? accentRgb : appTheme.mode === "light" ? theme.lightRgb : theme.rgb);
  let traceLine = $derived(themeId === "accent" ? `rgb(${accentRgb})` : appTheme.mode === "light" ? theme.lightLine : theme.line);
  function pickTheme(id: string) {
    themeId = id;
    store(THEME_KEY, id);
  }

  const savedHeight = Number(load(HEIGHT_KEY));
  let height = $state(
    Math.min(HEIGHT_MAX, Math.max(HEIGHT_MIN, savedHeight && savedHeight !== OLD_DEFAULT ? savedHeight : HEIGHT_DEFAULT)),
  );

  /** Drag the strip's bottom edge to make the trace taller or shorter. */
  function dragHeight(e: PointerEvent) {
    e.preventDefault();
    const grip = e.currentTarget as HTMLElement;
    grip.setPointerCapture(e.pointerId);
    const startY = e.clientY;
    const startH = height;
    const move = (m: PointerEvent) => {
      height = Math.round(Math.min(HEIGHT_MAX, Math.max(HEIGHT_MIN, startH + m.clientY - startY)));
    };
    const up = () => {
      grip.removeEventListener("pointermove", move);
      grip.removeEventListener("pointerup", up);
      store(HEIGHT_KEY, String(height));
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up);
  }

  function nudgeHeight(e: KeyboardEvent) {
    const step = e.shiftKey ? 40 : 10;
    if (e.key === "ArrowDown") height = Math.min(HEIGHT_MAX, height + step);
    else if (e.key === "ArrowUp") height = Math.max(HEIGHT_MIN, height - step);
    else return;
    e.preventDefault();
    store(HEIGHT_KEY, String(height));
  }

  /** The waterfall under the trace (on unless turned off), and the sweep across it (off unless turned on). */
  let waterfall = $state(load(FALL_KEY) !== "0");
  let sweep = $state(load(SWEEP_KEY) === "1");
  function toggleWaterfall() {
    waterfall = !waterfall;
    store(FALL_KEY, waterfall ? "1" : "0");
  }
  /** The festive season's touches (1 December to 6 January), on unless turned off: snow drifting down the waterfall,
   *  fairy lights along the top, and fireworks for a minute after midnight on New Year's Day. */
  const SNOW_KEY = "qsoxchange.spectrum.snow";
  const festive = inSeason();
  let snow = $state(festive && load(SNOW_KEY) !== "0");
  function toggleSnow() {
    snow = !snow;
    store(SNOW_KEY, snow ? "1" : "0");
  }
  function toggleSweep() {
    sweep = !sweep;
    store(SWEEP_KEY, sweep ? "1" : "0");
  }

  /** Back to how it comes out of the box: amber trace, the usual height, the whole band, the waterfall on, no sweep. */
  function resetView() {
    pickTheme("accent");
    resetHeight();
    range = null;
    if (!waterfall) toggleWaterfall();
    if (sweep) toggleSweep();
  }
  let refreshNote = $state("");
  /** Ask the cluster for its recent spots again, so the strip catches up. */
  async function refreshSpots() {
    refreshNote = "";
    try {
      await api.clusterRefresh();
    } catch (e) {
      refreshNote = errorText(e);
    }
  }

  function resetHeight() {
    height = HEIGHT_DEFAULT;
    store(HEIGHT_KEY, String(height));
  }
  let plan = $derived(PLANS[band]);
  /** The stretch of the band zoomed into, or none for the whole band. */
  let range = $state<{ lo: number; hi: number } | null>(null);
  $effect(() => {
    band;
    range = null;
  });
  /** The stretch of the band on show. */
  let view = $derived(range ?? (plan ? { lo: plan.lo, hi: plan.hi } : { lo: 0, hi: 1 }));
  /** The narrowest view the wheel zooms to, in kHz. */
  const MIN_SPAN = 2;

  /** Show `lo`–`hi` (kept inside the band), or the whole band if that's all of it. */
  function showRange(lo: number, hi: number) {
    const full = plan.hi - plan.lo;
    const span = Math.min(full, Math.max(MIN_SPAN, hi - lo));
    if (span >= full * 0.995) {
      range = null;
      return;
    }
    const start = Math.min(plan.hi - span, Math.max(plan.lo, lo));
    range = { lo: start, hi: start + span };
  }

  let strip = $state<HTMLElement>();
  let dragging = $state(false);

  /** A stretch being dragged across to zoom into it, from and to (0 to 1 across the view). */
  let picking = $state<{ a: number; b: number } | null>(null);

  /** Zoom in (factor below 1) or out round `at` (0 to 1 across the view): the buttons and keys. */
  function zoomBy(factor: number, at = 0.5) {
    if (!plan) return;
    const span = view.hi - view.lo;
    const next = Math.min(plan.hi - plan.lo, Math.max(MIN_SPAN, span * factor));
    const anchor = view.lo + at * span;
    showRange(anchor - at * next, anchor + (1 - at) * next);
  }

  /** Drag across the whole band to zoom into a stretch of it; zoomed in, a drag moves along the band. */
  function startPan(e: PointerEvent) {
    if (e.button !== 0) return;
    // Spots, the plan bar, the colour dots and the height bar keep their own clicks.
    if ((e.target as HTMLElement).closest("button, .resize, .scale")) return;
    if (!range) {
      startPick(e);
      return;
    }
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const start = { ...view };
    dragging = true;
    const move = (m: PointerEvent) => {
      const d = ((m.clientX - startX) / el.clientWidth) * (start.hi - start.lo);
      showRange(start.lo - d, start.hi - d);
    };
    const up = () => {
      dragging = false;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  /** Drag across the band to pick a stretch; let go to zoom into it (a click on its own does nothing). */
  function startPick(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    const at = (x: number) => Math.min(1, Math.max(0, (x - rect.left) / rect.width));
    const a = at(e.clientX);
    el.setPointerCapture(e.pointerId);
    let moved = false;
    const move = (m: PointerEvent) => {
      if (!moved && Math.abs(m.clientX - e.clientX) < 6) return;
      moved = true;
      picking = { a, b: at(m.clientX) };
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      const p = picking;
      picking = null;
      if (!p || Math.abs(p.b - p.a) < 0.005) return;
      const span = view.hi - view.lo;
      showRange(view.lo + Math.min(p.a, p.b) * span, view.lo + Math.max(p.a, p.b) * span);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  /** + and - zoom when the spectrum has the focus. */
  function zoomKeys(e: KeyboardEvent) {
    if (e.key === "+" || e.key === "=") zoomBy(0.6);
    else if (e.key === "-" || e.key === "_") zoomBy(1 / 0.6);
    else if (e.key === "0") range = null;
    else return;
    e.preventDefault();
  }

  // The wheel zooms around the pointer; sideways scrolling (or Shift) pans. Added
  // by hand, as the page must be stopped scrolling and Svelte's wheel handlers can't.
  $effect(() => {
    const el = strip;
    if (!el) return;
    const onwheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const at = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
      const span = view.hi - view.lo;
      const sideways = Math.abs(e.deltaX) > Math.abs(e.deltaY);
      if (sideways || e.shiftKey) {
        const d = (sideways ? e.deltaX : e.deltaY) / rect.width;
        showRange(view.lo + d * span, view.hi + d * span);
        return;
      }
      // Pinch gestures arrive as ctrl+wheel with small deltas.
      const factor = Math.exp(e.deltaY * (e.ctrlKey ? 0.02 : 0.0025));
      const next = Math.min(plan.hi - plan.lo, Math.max(MIN_SPAN, span * factor));
      const anchor = view.lo + at * span;
      showRange(anchor - at * next, anchor + (1 - at) * next);
    };
    el.addEventListener("wheel", onwheel, { passive: false });
    return () => el.removeEventListener("wheel", onwheel);
  });

  // Ages spots off the strip without waiting for a new one.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  /**
   * What a spot's colour says, from its best reason to work it, as the DX cluster tags it: on your chase list, a new
   * country, or new on this band or mode. "minor" is worth a look but not a new one (an award's new unit, a
   * confirmation still to get); "worked" is nothing new.
   */
  type Kind = "chase" | "new" | "band" | "minor" | "worked" | "mult" | "dupe";
  const KIND_OF: Record<Reason["kind"], Kind> = {
    chase: "chase",
    country: "new",
    band: "band",
    mode: "band",
    award: "minor",
    confirm: "minor",
    lotw: "minor",
  };
  /** A kind worth breaking off for: it glows, and in an everyday log the next-needed keys stop on it. */
  const isNeeded = (k: Kind) => k === "chase" || k === "new" || k === "band" || k === "mult";
  /** Where the next-needed keys stop: a needed station, or in a contest any station that isn't a dupe. */
  const stopsAt = (k: Kind) => (general ? isNeeded(k) : k !== "dupe");
  /** The look a kind takes: a new multiplier glows as a new country does. */
  const cls = (k: Kind) => (k === "mult" ? "new" : k);

  // ── A contest log: each spot judged by the contest's own rules, as N1MM+'s band map does ────────────
  /** Each call's status in the contest, from the backend; empty in an everyday log. */
  let contestStatus = $state.raw(new Map<string, SpotStatus>());
  let statusAsk = 0;
  $effect(() => {
    if (general) {
      contestStatus = new Map();
      return;
    }
    // Asked again when the band's spots change, and when a contact is logged (a new dupe, a mult taken).
    void qsos;
    const latest = new Map<string, Spot>();
    for (const s of spots) if (s.band === band && now - new Date(s.time).getTime() <= SHOW_MS) latest.set(s.call, s);
    const list = [...latest.values()];
    const ask = ++statusAsk;
    const timer = setTimeout(() => {
      api
        .spotStatus(list.map((s) => ({ call: s.call, band, mode: spotMode(band, s.freq_khz, s.comment) ?? "", freq_khz: s.freq_khz })))
        .then((got) => {
          if (ask === statusAsk) contestStatus = new Map(list.map((s, i) => [s.call, got[i]]));
        })
        .catch(() => {});
    }, 250);
    return () => clearTimeout(timer);
  });
  const contestKind = (st: SpotStatus | undefined): Kind =>
    !st ? "worked" : st.dupe || st.invalid ? "dupe" : st.new_mult ? "mult" : "worked";

  /** Each call's verdict on this band, as the DX cluster has it: every reason, best first. */
  let judged = $derived.by(() => {
    const out = new Map<string, { kind: Kind; top: Reason | null; why: string }>();
    for (const s of spots) {
      if (!general || s.band !== band || out.has(s.call)) continue;
      const v = stationVerdict(
        { call: s.call, dxcc: s.dxcc, band: s.band, mode: spotMode(s.band, s.freq_khz, s.comment) ?? null, cont: s.cont, cqz: s.cqz, country: s.country },
        qsos,
        { general, myCall, locator },
      );
      const top = v.reasons[0] ?? null;
      out.set(s.call, { kind: top ? KIND_OF[top.kind] : "worked", top, why: verdictText(v) });
    }
    return out;
  });
  const kindOf = (s: Spot): Kind => (general ? (judged.get(s.call)?.kind ?? "worked") : contestKind(contestStatus.get(s.call)));
  /** The tag on a needed spot's label: CHASE, ATNO, the band, or the mode. */
  const tagOf = (s: Spot) => {
    if (!general) return kindOf(s) === "mult" ? "MULT" : "";
    const j = judged.get(s.call);
    return j && isNeeded(j.kind) ? (j.top?.short ?? "") : "";
  };

  // ── Who's on the air now: the RBN's skimmers, asked for this band's spots every half minute ──────────
  /** Each call's skimmer reports on this band in the last ten minutes; `on` is false while RBN is off. */
  let rbn = $state.raw<{ on: boolean; heard: Map<string, RbnHeard> }>({ on: false, heard: new Map() });
  let rbnCalls = $derived.by(() => {
    const calls = new Set<string>();
    for (const s of spots) if (s.band === band && now - new Date(s.time).getTime() <= SHOW_MS) calls.add(s.call);
    return [...calls].sort().join(",");
  });
  $effect(() => {
    const calls = rbnCalls ? rbnCalls.split(",") : [];
    const on = band;
    const ask = () => {
      if (!calls.length) return;
      api
        .rbnHeard(calls.map((c) => [c, on] as [string, string | null]))
        .then((a) => (rbn = { on: a.on, heard: new Map(calls.flatMap((c, i) => (a.heard[i] ? [[c, a.heard[i]!] as const] : []))) }))
        .catch(() => {});
    };
    const first = setTimeout(ask, 400);
    const timer = setInterval(ask, 30_000);
    return () => {
      clearTimeout(first);
      clearInterval(timer);
    };
  });
  /** A CW or RTTY spot: the only ones skimmers can hear. */
  const skimmable = (s: Spot) => /^(CW|RTTY)$/.test(spotMode(band, s.freq_khz, s.comment) ?? "");
  /** The skimmers hearing a spot now, if any. */
  const skimOf = (s: Spot) => (rbn.on ? rbn.heard.get(s.call) : undefined);
  /** A CW or RTTY spot no skimmer has heard in ten minutes: likely gone. */
  const unheard = (s: Spot) => rbn.on && skimmable(s) && !rbn.heard.has(s.call);
  /** What the skimmers say of a spot, for its tooltip: "" where they couldn't hear it (phone, data) or RBN is off. */
  function rbnText(s: Spot): string {
    if (!rbn.on || !skimmable(s)) return "";
    const h = rbn.heard.get(s.call);
    if (!h) return "RBN: not heard by a skimmer in the last 10 minutes";
    const best = h.best_snr != null ? `, best ${h.best_snr} dB by ${h.best_by}${h.best_cont ? ` (${h.best_cont})` : ""}` : "";
    const near = h.near ? `, ${h.near} on your continent` : ", none on your continent";
    return `RBN: heard by ${h.skimmers} skimmer${h.skimmers === 1 ? "" : "s"} in the last 10 minutes${best}${near}${h.wpm ? ` · ${h.wpm} WPM` : ""}`;
  }

  /** This band's spots in the last half hour, the latest of each call, low to high. */
  let onBand = $derived.by(() => {
    if (!plan) return [];
    const latest = new Map<string, Spot>();
    for (const s of spots) {
      if (s.band !== band || now - new Date(s.time).getTime() > SHOW_MS) continue;
      if (s.freq_khz < view.lo || s.freq_khz > view.hi) continue;
      latest.set(s.call, s);
    }
    return [...latest.values()].sort((a, b) => a.freq_khz - b.freq_khz).map((s) => ({ s, kind: kindOf(s) }));
  });

  /** The spot for the call on the entry line, if it's on this band. */
  let picked = $derived(selected.trim() && onBand.some(({ s }) => s.call === selected.trim()) ? selected.trim() : "");

  const frac = (khz: number) => (khz - view.lo) / (view.hi - view.lo);

  /** How wide a signal is, in kHz: a CW note, an FT8 slot, an SSB voice. */
  const signalKhz = (khz: number) => (khz < plan.cw ? 0.4 : khz < plan.dig ? 0.6 : 2.4);

  /** The noise floor where nothing is spotted, the same each time for a band (it moves only when animated). */
  let floor = $derived.by(() => {
    if (!plan) return new Float32Array(0);
    let seed = Math.round(plan.lo) + 17;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    const out = new Float32Array(N + 1);
    for (let i = 0; i <= N; i++) out[i] = 8 + rnd() * 7 + Math.sin(i / 7) * 1.5;
    return out;
  });

  /** Each spot's peak, as where it is (0 to 1 across the view), how wide and how tall. */
  let peaks = $derived(
    plan
      ? onBand.map(({ s, kind }) => ({
          call: s.call,
          at: frac(s.freq_khz),
          w: Math.max(signalKhz(s.freq_khz) / (view.hi - view.lo), 0.0018),
          h: kind === "worked" ? 26 : 44,
        }))
      : [],
  );

  /** The trace's level at each point: the floor, `jitter` on it, and the peaks (each grown by `grow`). */
  function levels(jitter: (i: number) => number, grow: (call: string) => number): Float32Array {
    const out = new Float32Array(N + 1);
    for (let i = 0; i <= N; i++) out[i] = floor[i] + jitter(i);
    for (const p of peaks) {
      const g = grow(p.call);
      if (g <= 0) continue;
      // Only the points the peak reaches.
      const i0 = Math.max(0, Math.floor((p.at - p.w * 4) * N));
      const i1 = Math.min(N, Math.ceil((p.at + p.w * 4) * N));
      for (let i = i0; i <= i1; i++) out[i] += g * p.h * Math.exp(-((i / N - p.at) ** 2) / (2 * p.w * p.w));
    }
    return out;
  }
  /** A level as a height on the 60-high scale: peaks stop short of the top, leaving room for their labels. */
  const yOf = (level: number) => 60 - Math.min(level * 0.75, 42);

  /** The trace as it settles (no movement, every peak grown): where the dots and labels go. */
  let trace = $derived.by(() => {
    const lv = levels(() => 0, () => 1);
    return { ys: Array.from(lv, yOf) };
  });

  /** Height of a label, and the gap kept between labels and above a dot. */
  const LABEL_H = 16;
  const GAP = 3;
  let scopeH = $state(100);

  /**
   * Each spot's dot, and a label sitting just above its peak: needed spots are
   * placed first, then worked ones. A label that would overlap another moves
   * up until it's clear; one with no room keeps its dot, which still shows
   * and works the spot.
   */
  let marks = $derived.by(() => {
    const placed = onBand.map(({ s, kind }) => {
      const x = frac(s.freq_khz) * width;
      const tag = tagOf(s);
      const skim = skimOf(s);
      const w = s.call.length * 6.8 + 10 + (s.dxpedition ? 22 : 0) + (tag ? tag.length * 5.6 + 9 : 0) + (skim ? String(skim.skimmers).length * 5 + 3 : 0);
      const dotY = ((trace.ys[Math.round(frac(s.freq_khz) * N)] ?? 60) / 60) * scopeH;
      return { s, kind, x, w, dotY, ly: -1 };
    });
    const taken: { l: number; r: number; t: number }[] = [];
    const rank = (k: Kind) => (isNeeded(k) ? 0 : k === "dupe" ? 2 : 1);
    const order = [...placed].sort((a, b) => rank(a.kind) - rank(b.kind));
    for (const m of order) {
      const l = Math.max(0, Math.min(width - m.w, m.x - m.w / 2));
      const r = l + m.w;
      const clash = (t: number) =>
        taken.some((o) => r + GAP > o.l && l < o.r + GAP && t < o.t + LABEL_H + GAP && t + LABEL_H + GAP > o.t);
      let t = Math.max(1, m.dotY - LABEL_H - 6);
      while (t >= 1 && clash(t)) t -= LABEL_H + GAP;
      if (t >= 1) {
        taken.push({ l, r, t });
        m.ly = t;
        m.x = l + m.w / 2;
      }
    }
    return placed.map((m) => ({ ...m, dotX: frac(m.s.freq_khz) * width }));
  });

  let hiddenLabels = $derived(marks.filter((m) => m.ly < 0).length);

  // ── Animation: arrivals, the moving trace, the waterfall and the sweep ────────────

  /** Stay still for people who've asked for less motion. */
  const still = typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  /** When each call arrived on the strip while it was on show; ones already there when it opened aren't animated. */
  let arrived = new Map<string, number>();
  let known = new Set<string>();
  let knownBand = "";
  /** Calls arriving now (for a second and a half), for their ripple and typed-in label. */
  let fresh = $state<Set<string>>(new Set());
  const ARRIVE_MS = 1500;
  $effect(() => {
    const calls = onBand.map(({ s }) => s.call);
    if (knownBand !== band) {
      // A different band (or the first look): what's there now is simply there.
      knownBand = band;
      known = new Set(calls);
      arrived = new Map();
      return;
    }
    const t = performance.now();
    const added = calls.filter((c) => !known.has(c));
    for (const c of calls) known.add(c);
    if (!added.length || still) return;
    for (const c of added) arrived.set(c, t);
    fresh = new Set([...fresh, ...added]);
    setTimeout(() => {
      fresh = new Set([...fresh].filter((c) => !added.includes(c)));
    }, ARRIVE_MS);
  });
  /** How far a peak has grown: from the floor to full in 0.7 s, easing out. */
  function growOf(call: string, t: number): number {
    const a = arrived.get(call);
    if (a === undefined) return 1;
    const k = Math.min(1, (t - a) / 700);
    if (k >= 1) arrived.delete(call);
    return 1 - (1 - k) ** 3;
  }

  /** Smooth noise in two dimensions (across the band, and time), about -1 to 1. */
  function smooth(x: number, y: number): number {
    const h = (i: number, j: number) => {
      const n = Math.sin(i * 127.1 + j * 311.7) * 43758.5453;
      return (n - Math.floor(n)) * 2 - 1;
    };
    const xi = Math.floor(x);
    const yi = Math.floor(y);
    const fx = x - xi;
    const fy = y - yi;
    const sx = fx * fx * (3 - 2 * fx);
    const sy = fy * fy * (3 - 2 * fy);
    const a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
    const b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
    return a + (b - a) * sy;
  }

  let traceCanvas = $state<HTMLCanvasElement>();
  let fallCanvas = $state<HTMLCanvasElement>();
  let fallH = $state(60);
  /** The peak hold: the highest level lately at each point, sinking slowly. */
  let hold = new Float32Array(N + 1);
  let holdFor = "";

  /** The trace colour (as a CSS colour, and as "r, g, b") for the theme and the app's light or dark. */
  let ink = $derived({ line: traceLine, rgb: traceRgb.split(" ").join(", ") });
  let need = $derived(
    appTheme.mode === "light" ? { new: "230, 130, 0", band: "200, 160, 0", vfo: "211, 58, 44" } : { new: "255, 166, 48", band: "240, 216, 90", vfo: "255, 92, 77" },
  );
  /** A kind's colour on the canvases, as "r, g, b": the chase list in the app's colour, as the DX cluster has it. */
  const rgbOf = (k: Kind) =>
    k === "chase"
      ? accentRgb.split(" ").join(", ")
      : k === "new" || k === "mult"
        ? need.new
        : k === "band"
          ? need.band
          : k === "dupe"
            ? "128, 128, 128"
            : ink.rgb;

  /** The radio's passband: CW round its frequency, data and phone on their sideband (lower below 10 MHz for phone). */
  let passband = $derived.by(() => {
    if (freqKhz == null || !plan) return null;
    const [lo, hi] =
      freqKhz < plan.cw ? [freqKhz - 0.25, freqKhz + 0.25] : freqKhz < plan.dig ? [freqKhz, freqKhz + 3] : freqKhz < 10_000 ? [freqKhz - 2.7, freqKhz] : [freqKhz, freqKhz + 2.7];
    return { lo, hi };
  });

  /** Each call's streak on the waterfall: from its first spot in the last half hour to now, at its latest frequency. */
  let streaks = $derived.by(() => {
    if (!plan) return [];
    const first = new Map<string, { t: number; s: Spot }>();
    for (const s of spots) {
      if (s.band !== band) continue;
      const t = new Date(s.time).getTime();
      if (now - t > SHOW_MS) continue;
      const was = first.get(s.call);
      first.set(s.call, { t: was ? Math.min(was.t, t) : t, s });
    }
    return [...first.values()]
      .filter(({ s }) => s.freq_khz >= view.lo && s.freq_khz <= view.hi)
      .map(({ t, s }) => ({ t, at: frac(s.freq_khz), w: signalKhz(s.freq_khz) / (view.hi - view.lo), kind: kindOf(s) }));
  });

  /** The speckle drifting down the waterfall: made once, then tiled and moved. */
  let speckle: HTMLCanvasElement | null = null;
  function speckleFor(rgb: string): HTMLCanvasElement {
    if (speckle && speckle.dataset.rgb === rgb) return speckle;
    const c = document.createElement("canvas");
    c.width = 256;
    c.height = 128;
    const g = c.getContext("2d")!;
    let seed = 99;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    for (let k = 0; k < 900; k++) {
      g.fillStyle = `rgba(${rgb}, ${(0.04 + rnd() * 0.14).toFixed(3)})`;
      g.fillRect(Math.floor(rnd() * 256), Math.floor(rnd() * 128), 1 + Math.floor(rnd() * 2), 1);
    }
    c.dataset.rgb = rgb;
    speckle = c;
    return c;
  }

  /** Size a canvas to its box at the screen's pixel density; the context, drawing in CSS pixels. */
  function prepare(c: HTMLCanvasElement, w: number, h: number) {
    const dpr = window.devicePixelRatio || 1;
    const pw = Math.max(1, Math.round(w * dpr));
    const ph = Math.max(1, Math.round(h * dpr));
    if (c.width !== pw || c.height !== ph) {
      c.width = pw;
      c.height = ph;
    }
    const g = c.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    return g;
  }

  function drawTrace(t: number) {
    const c = traceCanvas;
    if (!c || !plan) return;
    const W = width;
    const H = scopeH;
    const g = prepare(c, W, H);
    const px = (i: number) => (i / N) * W;
    const py = (y: number) => (y / 60) * H;

    // Grid.
    g.strokeStyle = `rgba(${ink.rgb}, 0.1)`;
    g.lineWidth = 1;
    g.beginPath();
    for (const tk of ticks) {
      const x = Math.round(frac(tk.f) * W) + 0.5;
      g.moveTo(x, 0);
      g.lineTo(x, H);
    }
    g.stroke();

    // The radio's passband, shaded, under everything else.
    if (passband && passband.hi > view.lo && passband.lo < view.hi) {
      const x0 = Math.max(0, frac(passband.lo) * W);
      const x1 = Math.min(W, Math.max(x0 + 2, frac(passband.hi) * W));
      const grd = g.createLinearGradient(0, 0, 0, H);
      grd.addColorStop(0, `rgba(${need.vfo}, 0.05)`);
      grd.addColorStop(1, `rgba(${need.vfo}, 0.2)`);
      g.fillStyle = grd;
      g.fillRect(x0, 0, x1 - x0, H);
    }

    // The trace: the floor moves a little, as a live receiver's does; new peaks grow out of it.
    const tt = t / 1000;
    const lv = levels(still ? () => 0 : (i) => 2.6 * smooth(i * 0.18, tt * 1.7) + 1.2 * smooth(i * 0.9 + 50, tt * 4), (call) => growOf(call, t));
    const ys = Array.from(lv, yOf);

    // The peak hold: the highest lately, sinking about 10 a second; dropped when the view changes.
    const sig = `${band}|${view.lo}|${view.hi}`;
    if (holdFor !== sig) {
      hold = new Float32Array(lv);
      holdFor = sig;
    }
    for (let i = 0; i <= N; i++) hold[i] = Math.max(lv[i], hold[i] - (still ? 99 : 0.35));

    const path = new Path2D();
    ys.forEach((y, i) => (i ? path.lineTo(px(i), py(y)) : path.moveTo(px(i), py(y))));
    const fill = new Path2D(path);
    fill.lineTo(W, H);
    fill.lineTo(0, H);
    fill.closePath();
    const grd = g.createLinearGradient(0, 0, 0, H);
    grd.addColorStop(0, `rgba(${ink.rgb}, 0.35)`);
    grd.addColorStop(1, `rgba(${ink.rgb}, 0)`);
    g.fillStyle = grd;
    g.fill(fill);

    if (!still) {
      g.beginPath();
      for (let i = 0; i <= N; i++) {
        const y = py(yOf(hold[i]));
        i ? g.lineTo(px(i), y) : g.moveTo(px(i), y);
      }
      g.strokeStyle = `rgba(${ink.rgb}, 0.32)`;
      g.lineWidth = 1;
      g.stroke();
    }

    g.shadowColor = `rgba(${ink.rgb}, ${appTheme.mode === "light" ? 0.45 : 0.8})`;
    g.shadowBlur = 4;
    g.strokeStyle = ink.line;
    g.lineWidth = 1.3;
    g.stroke(path);
    g.shadowBlur = 0;

    // The sweep: a band of light crossing every seven seconds, the trace brighter in it and peaks flaring.
    if (sweep && !still) {
      const x = ((t % 7000) / 7000) * (W + 160) - 80;
      const beam = g.createLinearGradient(x - 60, 0, x + 60, 0);
      beam.addColorStop(0, `rgba(${ink.rgb}, 0)`);
      beam.addColorStop(0.5, `rgba(${ink.rgb}, 0.13)`);
      beam.addColorStop(1, `rgba(${ink.rgb}, 0)`);
      g.fillStyle = beam;
      g.fillRect(x - 60, 0, 120, H);
      g.save();
      g.beginPath();
      g.rect(x - 40, 0, 80, H);
      g.clip();
      g.shadowColor = ink.line;
      g.shadowBlur = 10;
      g.lineWidth = 2;
      g.stroke(path);
      g.restore();
      for (const m of marks) {
        const d = Math.abs(m.dotX - x);
        if (d > 30) continue;
        const k = 1 - d / 30;
        const rg = g.createRadialGradient(m.dotX, m.dotY, 0, m.dotX, m.dotY, 26);
        const rgb = rgbOf(m.kind);
        rg.addColorStop(0, `rgba(${rgb}, ${0.55 * k})`);
        rg.addColorStop(1, `rgba(${rgb}, 0)`);
        g.fillStyle = rg;
        g.fillRect(m.dotX - 26, m.dotY - 26, 52, 52);
      }
    }
    if (snow) drawLights(g, t, W);
  }

  function drawFall(t: number) {
    const c = fallCanvas;
    if (!c || !waterfall || !plan) return;
    const W = width;
    const H = fallH;
    const g = prepare(c, W, H);

    // The speckle, drifting down: the waterfall's sense of time passing.
    const sp = speckleFor(ink.rgb);
    const off = still ? 0 : ((t / 1000) * 14) % sp.height;
    for (let y = -sp.height + off; y < H; y += sp.height) for (let x = 0; x < W; x += sp.width) g.drawImage(sp, x, y);

    // Each spot's streak, from now at the top back to when it was first spotted.
    const at = Date.now();
    for (const st of streaks) {
      const y1 = Math.min(H, ((at - st.t) / SHOW_MS) * H);
      const w = Math.max(2, st.w * W);
      const x = st.at * W - w / 2;
      const rgb = rgbOf(st.kind);
      const grd = g.createLinearGradient(0, 0, 0, Math.max(1, y1));
      grd.addColorStop(0, `rgba(${rgb}, ${isNeeded(st.kind) ? 0.95 : st.kind === "dupe" ? 0.35 : 0.75})`);
      grd.addColorStop(1, `rgba(${rgb}, 0.18)`);
      g.fillStyle = grd;
      g.shadowColor = `rgba(${rgb}, 0.7)`;
      g.shadowBlur = 6;
      g.fillRect(x, 0, w, Math.max(2, y1));
    }
    g.shadowBlur = 0;

    if (snow && !still) drawSnow(g, t, W, H);
    if (snow && !still && fireworksNow()) drawFireworks(g, t, W, H);

    // Ten-minute marks down the side.
    g.font = "9px ui-monospace, Menlo, monospace";
    for (const m of [10, 20]) {
      const y = Math.round((m / 30) * H) + 0.5;
      g.strokeStyle = `rgba(${ink.rgb}, 0.12)`;
      g.setLineDash([2, 4]);
      g.beginPath();
      g.moveTo(0, y);
      g.lineTo(W, y);
      g.stroke();
      g.setLineDash([]);
      g.fillStyle = `rgba(${ink.rgb}, 0.5)`;
      g.fillText(`${m} min`, 4, y - 2);
    }
  }

  /** Fairy lights strung along the top of the spectrum, sagging between pegs and twinkling slowly. */
  function drawLights(g: CanvasRenderingContext2D, t: number, W: number) {
    const span = 90;
    const sag = 7;
    const wire = (x: number) => 2 + sag * Math.sin(((x % span) / span) * Math.PI);
    g.strokeStyle = "rgba(60, 90, 60, 0.8)";
    g.lineWidth = 1;
    g.beginPath();
    for (let x = 0; x <= W; x += 3) (x ? g.lineTo : g.moveTo).call(g, x, wire(x));
    g.stroke();
    const colours = ["255, 70, 70", "80, 220, 110", "255, 200, 60", "90, 160, 255"];
    for (let i = 0, x = 11; x < W; i++, x += 22) {
      const rgb = colours[i % colours.length];
      const glow = still ? 0.85 : 0.55 + 0.45 * Math.sin(t / 700 + i * 1.7);
      const y = wire(x) + 4;
      g.fillStyle = `rgba(${rgb}, ${glow})`;
      g.shadowColor = `rgba(${rgb}, ${glow})`;
      g.shadowBlur = 8;
      g.beginPath();
      g.ellipse(x, y, 2.2, 3.2, 0, 0, Math.PI * 2);
      g.fill();
    }
    g.shadowBlur = 0;
  }

  /** New Year's fireworks: a burst every 0.7 s somewhere across the waterfall, each spreading and fading. */
  function drawFireworks(g: CanvasRenderingContext2D, t: number, W: number, H: number) {
    const every = 700;
    const life = 1600;
    const colours = ["255, 90, 90", "255, 210, 80", "120, 220, 255", "180, 255, 140", "255, 140, 230"];
    const rand = (n: number) => {
      const x = Math.sin(n * 12.9898) * 43758.5453;
      return x - Math.floor(x);
    };
    const newest = Math.floor(t / every);
    for (let b = newest; b > newest - life / every - 1; b--) {
      const age = (t - b * every) / life;
      if (age < 0 || age > 1) continue;
      const cx = rand(b) * W;
      const cy = H * (0.15 + rand(b + 0.5) * 0.5);
      const rgb = colours[b % colours.length];
      g.fillStyle = `rgba(${rgb}, ${1 - age})`;
      for (let i = 0; i < 28; i++) {
        const a = (i / 28) * Math.PI * 2;
        const r = age * 55 * (0.7 + rand(b + i) * 0.3);
        g.beginPath();
        g.arc(cx + Math.cos(a) * r, cy + Math.sin(a) * r + age * age * 18, 1.6, 0, Math.PI * 2);
        g.fill();
      }
    }
  }

  /** Snowflakes falling and swaying: each one's place worked out from the time, so nothing is kept between frames. */
  function drawSnow(g: CanvasRenderingContext2D, t: number, W: number, H: number) {
    const count = Math.round(W / 22);
    const s = t / 1000;
    g.lineCap = "round";
    for (let i = 0; i < count; i++) {
      // Fixed per flake: where it falls, how fast, how big, how it sways.
      const r1 = ((i * 73) % 97) / 97;
      const r2 = ((i * 41) % 89) / 89;
      const r3 = ((i * 29) % 83) / 83;
      const size = 1.5 + r2 * 3;
      const speed = 8 + r3 * 14;
      const y = ((r2 * (H + 20) + s * speed) % (H + 20)) - 10;
      const x = r1 * W + Math.sin(s * (0.4 + r3 * 0.6) + i) * 10;
      const spin = s * (r1 - 0.5);
      g.strokeStyle = `rgba(235, 245, 255, ${0.45 + r3 * 0.45})`;
      g.lineWidth = size > 3 ? 1.2 : 0.9;
      g.beginPath();
      for (let k = 0; k < 3; k++) {
        const a = spin + (k * Math.PI) / 3;
        g.moveTo(x - Math.cos(a) * size, y - Math.sin(a) * size);
        g.lineTo(x + Math.cos(a) * size, y + Math.sin(a) * size);
      }
      g.stroke();
    }
  }

  // About 30 frames a second while it's on screen; none while the window is hidden. Still: drawn when things change.
  $effect(() => {
    if (!plan) return;
    if (still) {
      // Read what the picture depends on, so it's redrawn when any of it changes.
      void [peaks, ticks, ink, passband, streaks, width, scopeH, fallH, waterfall, marks];
      const t = performance.now();
      drawTrace(t);
      drawFall(t);
      return;
    }
    let raf = 0;
    let last = 0;
    const frame = (t: number) => {
      raf = requestAnimationFrame(frame);
      if (document.hidden || t - last < 33) return;
      last = t;
      drawTrace(t);
      drawFall(t);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  });

  let ticks = $derived.by(() => {
    if (!plan) return [];
    const out: { f: number; label: string }[] = [];
    const step = range ? niceStep((view.hi - view.lo) / 8) : plan.step;
    for (let f = Math.ceil(view.lo / step) * step; f < view.hi; f += step) {
      if (f > view.lo) out.push({ f, label: plan.lo >= 28000 && !range ? (f / 1000).toFixed(1) : String(+f.toFixed(1)) });
    }
    return out;
  });

  /** 1, 2 or 5 times a power of ten, at least `raw`. */
  function niceStep(raw: number): number {
    const p = 10 ** Math.floor(Math.log10(raw));
    return [1, 2, 5, 10].map((m) => m * p).find((s) => s >= raw) ?? 10 * p;
  }

  /** The band-plan segments in view, each clipped to it. */
  let segments = $derived.by(() => {
    if (!plan) return [];
    const span = view.hi - view.lo;
    return [
      { id: "CW" as Segment, from: plan.lo, to: plan.cw, label: "CW", cls: "cw" },
      { id: "DIG" as Segment, from: plan.cw, to: plan.dig, label: "DIGITAL", cls: "dig" },
      { id: "PH" as Segment, from: plan.dig, to: plan.hi, label: "PHONE", cls: "ph" },
    ]
      .filter((g) => g.to > g.from && g.to > view.lo && g.from < view.hi)
      .map((g) => {
        const lo = Math.max(g.from, view.lo);
        const hi = Math.min(g.to, view.hi);
        return { ...g, w: ((hi - lo) / span) * 100, whole: Math.abs(view.lo - g.from) < 0.01 && Math.abs(view.hi - g.to) < 0.01 };
      });
  });

  /** Zoom into a segment, or back out if it's what's on show. */
  function toggleSegment(g: { from: number; to: number; whole: boolean }) {
    if (g.whole) range = null;
    else showRange(g.from, g.to);
  }

  let needed = $derived(onBand.filter((m) => isNeeded(m.kind)).length);
  let dupes = $derived(onBand.filter((m) => m.kind === "dupe").length);

  /** A spot's tooltip: who and where, then every reason to work it and the beam heading, as the DX cluster has them. */
  function describe(s: Spot): string {
    const parts = [s.call, s.country ?? "", `${s.freq_khz.toFixed(1)} kHz`];
    if (s.dxpedition) parts.push(`DXpedition to ${s.dxpedition.entity}`);
    if (s.comment) parts.push(s.comment);
    parts.push(`spotted by ${s.spotter} at ${hhmm(s.time)}`);
    const st = contestStatus.get(s.call);
    const why = general
      ? judged.get(s.call)?.why || `Worked on ${band}`
      : !st
        ? ""
        : st.invalid
          ? "Doesn't count in this contest"
          : st.dupe
            ? `Dupe: worked already on ${band}`
            : [st.new_mult ? `New multiplier: ${st.mult}` : st.mult ? `Multiplier ${st.mult}, worked` : "", `${st.points} ${st.points === 1 ? "point" : "points"}`]
                .filter(Boolean)
                .join(" · ");
    return [parts.filter(Boolean).join(" · "), why, rbnText(s)].filter(Boolean).join("\n");
  }

  /**
   * Go to the next needed station up (1) or down (-1) the band from the radio (or the call on the entry line):
   * tune there and fill its call in, as a click does. Zoomed in, the view moves to show it. False when there's none.
   */
  /** Said for a few seconds when there's no needed station further along. */
  let nextNote = $state("");
  let nextTimer: ReturnType<typeof setTimeout> | undefined;
  /** The buttons' and keys' way in: go, or say there's none. */
  export function stepNeeded(dir: 1 | -1): Spot | null {
    const s = nextNeeded(dir);
    clearTimeout(nextTimer);
    nextNote = s ? "" : `No ${general ? "needed station" : "station to work"} further ${dir > 0 ? "up" : "down"} ${band}`;
    if (!s) nextTimer = setTimeout(() => (nextNote = ""), 3000);
    return s;
  }

  /** The needed stations anywhere on the band (not only in view), the latest spot of each, low to high. */
  let bandNeeded = $derived.by(() => {
    if (!plan) return [];
    const latest = new Map<string, Spot>();
    for (const s of spots) if (s.band === band && now - new Date(s.time).getTime() <= SHOW_MS) latest.set(s.call, s);
    return [...latest.values()].filter((s) => stopsAt(kindOf(s))).sort((a, b) => a.freq_khz - b.freq_khz);
  });

  export function nextNeeded(dir: 1 | -1): Spot | null {
    const want = bandNeeded;
    const pickedSpot = picked ? want.find((s) => s.call === picked) : undefined;
    const from = pickedSpot?.freq_khz ?? freqKhz ?? (dir > 0 ? -Infinity : Infinity);
    // Past the station already picked or tuned to (a spot within 50 Hz is the same one).
    const next = dir > 0 ? want.find((s) => s.freq_khz > from + 0.05) : want.findLast((s) => s.freq_khz < from - 0.05);
    if (!next) return null;
    if (range && (next.freq_khz < view.lo || next.freq_khz > view.hi)) {
      const w = view.hi - view.lo;
      showRange(next.freq_khz - w / 2, next.freq_khz + w / 2);
    }
    onspot(next);
    return next;
  }
</script>

{#if plan}
  <!-- Dragging is a pointer shortcut; the wheel, keys on the plan bar and the spots cover the same. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="strip"
    bind:this={strip}
    bind:clientWidth={width}
    class:pannable={!!range}
    class:dragging
    onpointerdown={startPan}
    onkeydown={zoomKeys}
    tabindex="-1"
    aria-label="{band} spectrum: cluster spots"
    style:--sp-line={traceLine}
    style:--sp-rgb={traceRgb}
    style:--chase-rgb={accentRgb}
  >
    <div class="plan">
      {#each segments as g (g.cls)}
        <button
          class={g.cls}
          style:width="{g.w}%"
          title={g.whole ? "Show the whole band" : `Zoom into the ${g.label.toLowerCase()} segment`}
          aria-label={g.whole ? "Show the whole band" : `Zoom into the ${g.label.toLowerCase()} segment`}
          onclick={() => toggleSegment(g)}
        >
          {g.w > 6 ? (g.whole ? `${g.label} · whole band ⤢` : g.label) : ""}
        </button>
      {/each}
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scope"
      bind:clientHeight={scopeH}
      style:height="min({height}px, max({HEIGHT_MIN}px, 30vh))"
      title="Illustrative: peaks are drawn where cluster spots are, not from the radio. Drag across a stretch to zoom into it, or scroll, or use + and −; zoomed in, drag (or scroll sideways) to move along the band; double-click for the whole band"
      ondblclick={() => (range = null)}
    >
      <canvas class="trace" bind:this={traceCanvas} aria-hidden="true"></canvas>
      {#if picking}
        <span class="pick" style:left="{Math.min(picking.a, picking.b) * 100}%" style:width="{Math.abs(picking.b - picking.a) * 100}%"></span>
      {/if}
      {#each marks as m (m.s.call)}
        {#if m.ly >= 0}
          {#if m.dotY - (m.ly + LABEL_H) > 3}
            <span class="lead {cls(m.kind)}" style:left="{m.dotX}px" style:top="{m.ly + LABEL_H}px" style:height="{m.dotY - (m.ly + LABEL_H)}px"></span>
          {/if}
          <button
            class="chip {cls(m.kind)}"
            class:picked={m.s.call === picked}
            class:dxp={!!m.s.dxpedition}
            class:typing={fresh.has(m.s.call)}
            class:unheard={unheard(m.s)}
            style:--letters={m.s.call.length}
            style:left="{m.x}px"
            style:top="{m.ly}px"
            title={`${describe(m.s)}\nClick to tune and fill the call, right-click for more.`}
            onclick={() => onspot(m.s)}
            oncontextmenu={(e) => openMenu(e, m.s)}
          >
            {m.s.call}{#if skimOf(m.s)}<sup class="rbn" class:near={skimOf(m.s)!.near > 0}>{skimOf(m.s)!.skimmers}</sup>{/if}{#if m.s.dxpedition}<i>DXP</i>{/if}{#if tagOf(m.s)}<b class="why">{tagOf(m.s)}</b>{/if}
          </button>
        {/if}
        {#if fresh.has(m.s.call)}
          <!-- Just arrived: a ripple spreads from it (bigger for a needed one). -->
          <span class="ripple {cls(m.kind)}" style:left="{m.dotX}px" style:top="{m.dotY}px"></span>
        {/if}
        {#if isNeeded(m.kind)}
          <!-- A beam of light down to the baseline and a halo, so needed spots stand out. -->
          <span class="beam {cls(m.kind)}" style:left="{m.dotX}px" style:top="{m.dotY}px"></span>
          <span class="halo {cls(m.kind)}" style:left="{m.dotX}px" style:top="{m.dotY}px"></span>
        {/if}
        <button
          class="dot {cls(m.kind)}"
          class:picked={m.s.call === picked}
          class:unheard={unheard(m.s)}
          class:near={(skimOf(m.s)?.near ?? 0) > 0}
          style:left="{m.dotX}px"
          style:top="{m.dotY}px"
          title={`${describe(m.s)}\nClick to tune and fill the call, right-click for more.`}
          aria-label="{m.s.call} on {m.s.freq_khz.toFixed(1)}"
          onclick={() => onspot(m.s)}
          oncontextmenu={(e) => openMenu(e, m.s)}
        >
          {#if m.s.dxpedition}<span class="ring"></span>{/if}
        </button>
      {/each}
      {#if freqKhz != null && freqKhz >= view.lo && freqKhz <= view.hi}
        <span class="vfo" class:glide={!still} style:left="{frac(freqKhz) * 100}%" title="The radio: {freqKhz.toFixed(2)} kHz"></span>
      {/if}
    </div>
    {#if waterfall}
      <div
        class="fall"
        bind:clientHeight={fallH}
        style:height="min({Math.round(height * 0.55)}px, 18vh)"
        title="The waterfall: each spot's streak runs from when it was first spotted (in the last 30 minutes, at the bottom) to now, at the top"
      >
        <canvas bind:this={fallCanvas} aria-hidden="true"></canvas>
      </div>
    {/if}
    <div class="scale">
      {#each ticks as t (t.f)}
        <span class="tick" aria-hidden="true" style:left="{frac(t.f) * 100}%">{t.label}</span>
      {/each}
      {#if picked && onclear}
        <button class="clear" onclick={onclear} title="Clear the call and fields, as Esc does. The radio stays where it is.">
          ✕ clear {picked}
        </button>
      {/if}
      <div class="right">
      {#if nextNote}<span class="summary note" role="status">{nextNote}</span>{/if}
      <span
        class="summary"
        class:hidden={!!nextNote}
        title={(onBand.length
          ? `${onBand.length} spots · ${general ? `${needed} needed` : `${needed} new mults · ${dupes} dupes`}${hiddenLabels ? ` · ${hiddenLabels} unlabelled (hover the dots, or zoom)` : ""}`
          : `No spots ${range ? "here" : `on ${band}`} in the last 30 minutes`) +
          (range ? ` · ${(view.hi - view.lo).toFixed(view.hi - view.lo < 20 ? 1 : 0)} kHz in view · double-click to reset` : "")}
      >
        {onBand.length
          ? `${onBand.length} spots · ${general ? `${needed} needed` : `${needed} new mults · ${dupes} dupes`}${hiddenLabels ? ` · ${hiddenLabels} unlabelled (hover the dots, or zoom)` : ""}`
          : `No spots ${range ? "here" : `on ${band}`} in the last 30 minutes`}
        {range ? ` · ${(view.hi - view.lo).toFixed(view.hi - view.lo < 20 ? 1 : 0)} kHz in view · double-click to reset` : ""}
      </span>
      <span class="themes">
      <button
        class="act"
        onclick={() => stepNeeded(-1)}
        disabled={!bandNeeded.length}
        title={general
          ? "The next needed station down the band: tune to it and fill its call in (Ctrl+↓)"
          : "The next station down the band that isn't a dupe: tune to it and fill its call in (Ctrl+↓)"}
        aria-label="Next needed station down the band">◀ {general ? "Needed" : "Next"}</button
      >
      <button
        class="act"
        onclick={() => stepNeeded(1)}
        disabled={!bandNeeded.length}
        title={general
          ? "The next needed station up the band: tune to it and fill its call in (Ctrl+↑)"
          : "The next station up the band that isn't a dupe: tune to it and fill its call in (Ctrl+↑)"}
        aria-label="Next needed station up the band">{general ? "Needed" : "Next"} ▶</button
      >
      <button class="act zoom" onclick={() => zoomBy(1 / 0.6)} disabled={!range} title="Zoom out (or the - key)" aria-label="Zoom out">−</button>
      <button class="act zoom" onclick={() => zoomBy(0.6)} title="Zoom in (or the + key). You can also drag across the spectrum to zoom into a stretch of it" aria-label="Zoom in">+</button>
      <button class="act" class:lit={waterfall} onclick={toggleWaterfall} aria-pressed={waterfall} title="The waterfall under the trace: each spot's streak over the last 30 minutes">Waterfall</button>
      {#if festive}
        <button class="act" class:lit={snow} onclick={toggleSnow} aria-pressed={snow} title="Festive touches: snow on the waterfall, fairy lights along the top, and fireworks at midnight on New Year's Day" aria-label="Festive touches">❄</button>
      {/if}
      <button class="act" class:lit={sweep} onclick={toggleSweep} aria-pressed={sweep} title="Sweep: a band of light that crosses the spectrum every seven seconds, like a radar scan, lighting up the peaks as it passes. For the look only: it shows nothing more{still ? '. Off while Windows is set to reduce animations' : ''}">Sweep</button>
      <button class="act" onclick={refreshSpots} title={refreshNote || "Ask the DX cluster for its recent spots again (sh/dx)"} aria-label="Refresh spots from the cluster">↻</button>
      <button class="act" onclick={resetView} title="Reset the spectrum to its factory view: the app's colour, default height, whole band, waterfall on, no sweep" aria-label="Reset the spectrum view">Reset</button>
      <span class="colours" role="radiogroup" aria-label="Spectrum colour">
        <button
          role="radio"
          class="follow"
          aria-checked={themeId === "accent"}
          aria-label="The app's colour"
          title="The app's colour: follows the colour bar at the top of the window"
          class:on={themeId === "accent"}
          onclick={() => pickTheme("accent")}
        ></button>
        {#each THEMES as t (t.id)}
          <button
            role="radio"
            aria-checked={t.id === themeId}
            aria-label={appTheme.mode === "light" ? (t.lightName ?? t.name) : t.name}
            title="{appTheme.mode === 'light' ? (t.lightName ?? t.name) : t.name} trace"
            class:on={t.id === themeId}
            style:background={appTheme.mode === "light" ? t.lightLine : t.line}
            onclick={() => pickTheme(t.id)}
          ></button>
        {/each}
      </span>
      </span>
      </div>
    </div>
    <!-- A focusable separator is the ARIA pattern for a resize handle. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="resize"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Spectrum height"
      aria-valuenow={height}
      aria-valuemin={HEIGHT_MIN}
      aria-valuemax={HEIGHT_MAX}
      tabindex="0"
      title="Drag to make the spectrum taller or shorter; double-click for the usual height"
      onpointerdown={dragHeight}
      onkeydown={nudgeHeight}
      ondblclick={resetHeight}
    ></div>
  </div>
{#if menu && onlookup}
  <SpotMenu spot={menu.spot} x={menu.x} y={menu.y} {onlookup} onwork={onspot} onchat={chatOn ? postSpot : undefined} onclose={() => (menu = null)} />
{/if}
{/if}

<style>
  /* Colours, dark by default; the light theme below swaps them all. */
  .strip {
    --sp-bg: var(--readout-bg);
    --sp-edge: var(--readout-border);
    --sp-inset: inset 0 2px 6px rgb(0 0 0 / 0.6);
    --chip-bg: #16181b;
    --chip-edge: #2d3137;
    --chip-fg: #b3ab9e;
    --chip-hover: #ffd08a;
    --new: #ffa630;
    --new-text: #ffb347;
    --new-rgb: 255 166 48;
    --band: #f0d85a;
    --band-text: #f6e07a;
    --band-rgb: 240 216 90;
    --worked-dot: #8f877b;
    --lead: #3a3a36;
    --vfo: #ff5c4d;
    --vfo-rgb: 255 92 77;
    --cw: #5fd38a;
    --dig: #8fb4ff;
    --ph: #ffa630;
    --scale-fg: var(--readout-dim);
    --summary-fg: #8a6a3e;
    --core: #fff3d6;
    --glow-strength: 1;

    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--sp-bg);
    border: 1px solid var(--sp-edge);
    border-radius: var(--radius);
    box-shadow: var(--sp-inset);
    overflow: hidden;
    user-select: none;
  }
  :global(:root[data-theme="light"]) .strip {
    --sp-bg: #fbf9f4;
    --sp-edge: var(--border);
    --sp-inset: inset 0 1px 3px rgb(0 0 0 / 0.12);
    --chip-bg: #ffffff;
    --chip-edge: #c9c1b3;
    --chip-fg: #5b5348;
    --chip-hover: #9a5200;
    --new: #d27300;
    --new-text: #a85a00;
    --new-rgb: 230 130 0;
    --band: #b38f00;
    --band-text: #7d6500;
    --band-rgb: 200 160 0;
    --worked-dot: #9c9488;
    --lead: #d6cfc2;
    --vfo: #d33a2c;
    --vfo-rgb: 211 58 44;
    --cw: #1d7f43;
    --dig: #2d5fb8;
    --ph: #a85a00;
    --scale-fg: #8a7a60;
    --summary-fg: #7a6a50;
    --core: #fff8ea;
    --glow-strength: 0.6;
  }
  .strip {
    cursor: crosshair;
  }
  .strip:focus {
    outline: none;
  }
  .strip.pannable {
    cursor: grab;
  }
  .strip.dragging {
    cursor: grabbing;
  }
  .plan {
    display: flex;
    height: 11px;
    font-size: 0.55rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    line-height: 11px;
    text-align: center;
  }
  .plan button {
    all: unset;
    box-sizing: border-box;
    border-right: 1px solid var(--sp-bg);
    overflow: hidden;
    white-space: nowrap;
    cursor: zoom-in;
  }
  .plan button:hover,
  .plan button:focus-visible {
    filter: brightness(1.3);
  }
  .plan .cw {
    background: color-mix(in srgb, var(--cw) 16%, transparent);
    color: var(--cw);
  }
  .plan .dig {
    background: color-mix(in srgb, var(--dig) 16%, transparent);
    color: var(--dig);
  }
  .plan .ph {
    background: color-mix(in srgb, var(--ph) 13%, transparent);
    color: var(--ph);
  }
  .chip {
    all: unset;
    position: absolute;
    transform: translateX(-50%);
    padding: 0 4px;
    border: 1px solid var(--chip-edge);
    border-radius: 3px;
    background: var(--chip-bg);
    font-family: ui-monospace, "Cascadia Mono", Menlo, Consolas, monospace;
    font-size: 0.72rem;
    font-weight: 700;
    line-height: 14px;
    white-space: nowrap;
    color: var(--chip-fg);
    cursor: pointer;
  }
  .chip:hover,
  .chip:focus-visible {
    border-color: var(--new);
    color: var(--chip-hover);
  }
  .chip.new,
  .chip.band {
    z-index: 1;
  }
  .chip.new {
    color: var(--new-text);
    border-color: var(--new);
    text-shadow: 0 0 6px rgb(var(--new-rgb) / calc(0.9 * var(--glow-strength)));
    box-shadow: 0 0 8px rgb(var(--new-rgb) / calc(0.45 * var(--glow-strength)));
  }
  .chip.band {
    color: var(--band-text);
    border-color: var(--band);
    text-shadow: 0 0 6px rgb(var(--band-rgb) / calc(0.8 * var(--glow-strength)));
    box-shadow: 0 0 8px rgb(var(--band-rgb) / calc(0.35 * var(--glow-strength)));
  }
  /* On the chase list: the app's colour, as the DX cluster tags it. */
  .chip.chase {
    z-index: 1;
    color: rgb(var(--chase-rgb));
    border-color: rgb(var(--chase-rgb));
    text-shadow: 0 0 6px rgb(var(--chase-rgb) / calc(0.9 * var(--glow-strength)));
    box-shadow: 0 0 8px rgb(var(--chase-rgb) / calc(0.45 * var(--glow-strength)));
  }
  /* Worth a look, not a new one (an award's new unit, a confirmation to get): said in the tooltip. */
  .summary.hidden {
    display: none;
  }
  .summary.note {
    color: var(--warn, inherit);
  }
  /* A contest's dupe: greyed, as in N1MM+'s band map. */
  .chip.dupe {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .dot.dupe {
    opacity: 0.4;
  }
  /* A CW or RTTY spot no skimmer has heard in ten minutes: probably gone. */
  .chip.unheard {
    opacity: 0.5;
  }
  .dot.unheard {
    opacity: 0.35;
  }
  /* How many RBN skimmers hear it now; brighter when one is on your continent. */
  .chip .rbn {
    margin-left: 2px;
    font-size: 0.58rem;
    font-weight: 400;
    opacity: 0.7;
  }
  .chip .rbn.near {
    color: var(--ok);
    font-weight: 700;
    opacity: 1;
  }
  /* Heard by a skimmer on your continent: a ring of the same green. */
  .dot.near {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--ok) 70%, transparent);
  }
  .chip.minor {
    border-style: dashed;
  }
  /* Why it's needed, as the DX cluster's tag: CHASE, ATNO, the band or the mode. */
  .chip .why {
    margin-left: 4px;
    padding: 0 3px;
    border-radius: 2px;
    font-size: 0.58rem;
    font-weight: 700;
    color: var(--chip-bg);
    text-shadow: none;
  }
  .chip.new .why {
    background: var(--new);
  }
  .chip.band .why {
    background: var(--band);
  }
  .chip.chase .why {
    background: rgb(var(--chase-rgb));
  }
  .chip i {
    margin-left: 3px;
    padding: 0 2px;
    border-radius: 2px;
    background: var(--new);
    color: var(--chip-bg);
    font-size: 0.55rem;
    font-style: normal;
    text-shadow: none;
  }
  .scope {
    position: relative;
  }
  canvas.trace,
  .fall canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .fall {
    position: relative;
    border-top: 1px solid rgb(var(--sp-rgb) / 0.18);
    background: linear-gradient(to bottom, rgb(var(--sp-rgb) / 0.05), transparent);
  }
  /* A new call's label types in, a letter at a time. */
  .chip.typing {
    animation: type 0.55s steps(var(--letters), end) both;
  }
  @keyframes type {
    from {
      clip-path: inset(0 100% 0 0);
    }
    to {
      clip-path: inset(0 0 0 0);
    }
  }
  .ripple {
    position: absolute;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1.5px solid rgb(var(--sp-rgb) / 0.9);
    pointer-events: none;
    animation: ripple 1.3s ease-out both;
  }
  .ripple.new {
    border-color: var(--new);
    animation-duration: 1.5s;
  }
  .ripple.chase {
    border-color: rgb(var(--chase-rgb));
    animation-duration: 1.5s;
  }
  .ripple.band {
    border-color: var(--band);
    animation-duration: 1.5s;
  }
  @keyframes ripple {
    from {
      transform: translate(-50%, -50%) scale(0.6);
      opacity: 1;
    }
    to {
      transform: translate(-50%, -50%) scale(5);
      opacity: 0;
    }
  }
  .lead {
    position: absolute;
    border-left: 1px dashed var(--lead);
  }
  .lead.new {
    border-color: rgb(var(--new-rgb) / 0.5);
  }
  .lead.chase {
    border-color: rgb(var(--chase-rgb) / 0.5);
  }
  .lead.band {
    border-color: rgb(var(--band-rgb) / 0.45);
  }
  .dot {
    all: unset;
    position: absolute;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    transform: translate(-50%, -50%);
    background: var(--worked-dot);
    cursor: pointer;
  }
  /* A bigger target than the dot. */
  .dot::before {
    content: "";
    position: absolute;
    inset: -6px;
  }
  .dot:hover,
  .dot:focus-visible {
    outline: 2px solid var(--chip-hover);
    outline-offset: 2px;
  }
  .dot.new {
    width: 10px;
    height: 10px;
    background: radial-gradient(circle, var(--core) 0 25%, var(--new) 60%);
    box-shadow: 0 0 4px var(--new), 0 0 10px var(--new), 0 0 22px rgb(var(--new-rgb) / calc(0.9 * var(--glow-strength)));
  }
  .dot.chase {
    width: 10px;
    height: 10px;
    background: radial-gradient(circle, var(--core) 0 25%, rgb(var(--chase-rgb)) 60%);
    box-shadow: 0 0 4px rgb(var(--chase-rgb)), 0 0 10px rgb(var(--chase-rgb)), 0 0 22px rgb(var(--chase-rgb) / calc(0.9 * var(--glow-strength)));
  }
  .dot.band {
    width: 10px;
    height: 10px;
    background: radial-gradient(circle, var(--core) 0 25%, var(--band) 60%);
    box-shadow: 0 0 4px var(--band), 0 0 10px var(--band), 0 0 22px rgb(var(--band-rgb) / calc(0.85 * var(--glow-strength)));
  }
  .halo {
    position: absolute;
    width: 46px;
    height: 46px;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    pointer-events: none;
    animation: breathe 2.4s ease-in-out infinite;
  }
  .halo.new {
    background: radial-gradient(circle, rgb(var(--new-rgb) / calc(0.55 * var(--glow-strength))), rgb(var(--new-rgb) / 0) 65%);
  }
  .halo.chase {
    background: radial-gradient(circle, rgb(var(--chase-rgb) / calc(0.55 * var(--glow-strength))), rgb(var(--chase-rgb) / 0) 65%);
  }
  .halo.band {
    background: radial-gradient(circle, rgb(var(--band-rgb) / calc(0.45 * var(--glow-strength))), rgb(var(--band-rgb) / 0) 65%);
  }
  @keyframes breathe {
    50% {
      opacity: 0.55;
    }
  }
  .beam {
    position: absolute;
    bottom: 0;
    width: 8px;
    transform: translateX(-50%);
    pointer-events: none;
  }
  .beam.new {
    background: linear-gradient(to bottom, rgb(var(--new-rgb) / calc(0.5 * var(--glow-strength))), rgb(var(--new-rgb) / 0));
  }
  .beam.chase {
    background: linear-gradient(to bottom, rgb(var(--chase-rgb) / calc(0.5 * var(--glow-strength))), rgb(var(--chase-rgb) / 0));
  }
  .beam.band {
    background: linear-gradient(to bottom, rgb(var(--band-rgb) / calc(0.4 * var(--glow-strength))), rgb(var(--band-rgb) / 0));
  }
  .ring {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 10px;
    height: 10px;
    border: 1.5px solid var(--new);
    border-radius: 50%;
    animation: ring 1.6s ease-out infinite;
  }
  @keyframes ring {
    from {
      transform: translate(-50%, -50%) scale(1);
      opacity: 0.9;
    }
    to {
      transform: translate(-50%, -50%) scale(2.6);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ring,
    .halo,
    .ripple,
    .chip.typing {
      animation: none;
    }
  }
  .vfo {
    position: absolute;
    top: 0;
    bottom: 0;
    border-left: 1.5px solid var(--vfo);
    box-shadow: 0 0 6px rgb(var(--vfo-rgb) / calc(0.8 * var(--glow-strength))), 0 0 14px rgb(var(--vfo-rgb) / calc(0.45 * var(--glow-strength)));
  }
  /* The tuning cursor glides to a new frequency instead of jumping. */
  .vfo.glide {
    transition: left 0.35s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  /* The summary and the buttons share the right of the scale; the summary gives way. */
  .scale .right {
    position: absolute;
    right: 6px;
    top: 0;
    left: 30%;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    height: 14px;
    pointer-events: none;
  }
  .scale .right > * {
    pointer-events: auto;
  }
  /* The summary and the buttons cover the scale's numbers under them, gap included. */
  .scale .right .themes {
    background: var(--sp-bg);
    padding-left: 8px;
    margin-left: -8px;
  }
  .themes {
    display: flex;
    flex: none;
    gap: 3px;
  }
  .themes .act.zoom {
    font-size: 0.8rem;
    font-weight: 700;
    padding: 0 5px;
  }
  .themes .act:disabled {
    opacity: 0.25;
    cursor: default;
  }
  /* The stretch being dragged across, to zoom into. */
  .pick {
    position: absolute;
    top: 0;
    bottom: 0;
    background: rgb(var(--sp-rgb) / 0.16);
    border-left: 1px solid rgb(var(--sp-rgb) / 0.7);
    border-right: 1px solid rgb(var(--sp-rgb) / 0.7);
    pointer-events: none;
  }
  .themes .act.lit {
    opacity: 1;
    color: var(--chip-hover);
  }
  .colours {
    display: flex;
    gap: 3px;
    align-items: center;
  }
  .themes {
    align-items: center;
  }
  .themes .act {
    all: unset;
    font-size: 0.65rem;
    line-height: 1;
    padding: 1px 4px;
    border-radius: 3px;
    color: var(--chip-fg);
    opacity: 0.6;
    cursor: pointer;
  }
  .themes .act:hover,
  .themes .act:focus-visible {
    opacity: 1;
    background: rgb(255 255 255 / 0.1);
  }
  .colours button {
    all: unset;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    opacity: 0.55;
    cursor: pointer;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.35);
  }
  .colours button:hover,
  .colours button:focus-visible {
    opacity: 1;
  }
  /* The app's colour: a ring of the hue bar's colours round the accent itself. */
  .colours button.follow {
    background: radial-gradient(circle, var(--accent) 0 38%, transparent 40%),
      conic-gradient(#ff5a5a, #ffd84a, #5aff8a, #4ad8ff, #7a6bff, #ff5ad8, #ff5a5a);
  }
  .colours button.on {
    opacity: 1;
    box-shadow: 0 0 0 1px var(--sp-bg), 0 0 0 2px currentColor;
    color: var(--chip-hover);
  }
  .resize {
    height: 6px;
    cursor: row-resize;
    touch-action: none;
    border-top: 1px solid color-mix(in srgb, var(--chip-fg) 12%, transparent);
  }
  .resize:hover,
  .resize:focus-visible {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
    outline: none;
  }
  .scale {
    position: relative;
    height: 14px;
    font-family: ui-monospace, "Cascadia Mono", Menlo, Consolas, monospace;
    font-size: 0.6rem;
    color: var(--scale-fg);
  }
  .scale .tick {
    position: absolute;
    top: 1px;
    transform: translateX(-50%);
  }
  .chip.picked,
  .dot.picked {
    outline: 2px solid var(--chip-hover);
    outline-offset: 2px;
    z-index: 2;
  }
  .scale .clear {
    all: unset;
    position: absolute;
    left: 6px;
    top: 0;
    padding: 0 6px;
    border: 1px solid var(--new);
    border-radius: 3px;
    background: var(--sp-bg);
    color: var(--chip-hover);
    font-family: system-ui, sans-serif;
    font-size: 0.65rem;
    font-weight: 600;
    line-height: 12px;
    cursor: pointer;
    z-index: 3;
  }
  .scale .clear:hover,
  .scale .clear:focus-visible {
    background: var(--new);
    color: var(--sp-bg);
  }
  .scale .summary {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-family: system-ui, sans-serif;
    color: var(--summary-fg);
    background: var(--sp-bg);
    padding-left: 6px;
  }
</style>
