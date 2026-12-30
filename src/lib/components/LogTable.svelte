<script lang="ts">
  import {
    dateText,
    hhmm,
    rangeTest,
    zoneLabel,
    type ContestDef,
    type DateRange,
    type FetchStep,
    type QsoRow,
  } from "$lib/api";
  import { wpxPrefix } from "$lib/callsign";
  import { rotator, turnToCall } from "$lib/rotator.svelte";
  import Countdown from "./Countdown.svelte";

  let {
    rows,
    contest,
    highlight = "",
    callFilter = "",
    range = $bindable({ from: "", to: "" }),
    onedit,
    ondelete,
    ondeleteMany,
    onspot,
    onupload,
    uploadStatus = null,
    onuploadclose,
    onfetch,
    fetchSteps = null,
    onfetchclose,
    ondone,
    hostCall = "",
    multiOp = false,
    ownCall = "",
  }: {
    rows: QsoRow[];
    contest: ContestDef;
    /** Rows with this call are highlighted. */
    highlight?: string;
    /** The callsign being typed: only its contacts are shown. */
    callFilter?: string;
    /** Dates to show the log between, in general logs. */
    range?: DateRange;
    /** On a shared log: shows who made each contact. The host's own have no name of their own, so they show this. */
    hostCall?: string;
    /** A multi-operator log (by its category): shows who made each contact, beside Status. */
    multiOp?: boolean;
    /** This station's callsign, for a contact that doesn't say who made it. */
    ownCall?: string;
    onedit: (row: QsoRow) => void;
    ondelete: (row: QsoRow) => void;
    /** Several selected contacts deleted at once. */
    ondeleteMany?: (rows: QsoRow[]) => void;
    /** Post this contact's station to the DX cluster as a spot: opens the spot box for a comment first. */
    onspot?: (row: QsoRow) => void;
    /** Send these contacts to an online log; none when it can't be done from here (a joined log). */
    onupload?: (rows: QsoRow[], to: "qrz" | "clublog" | "lotw" | "eqsl") => void;
    /** An upload under way (with how far, when it's known) or how it went. */
    uploadStatus?: { text: string; state: "busy" | "ok" | "bad"; done?: number; total?: number } | null;
    onuploadclose?: () => void;
    /** Fetch confirmations from LoTW, Club Log and the QRZ Logbook; none when it can't be done from here. */
    onfetch?: () => void;
    /** How the fetch is going, a step for each service; null when none has been made. */
    fetchSteps?: FetchStep[] | null;
    onfetchclose?: () => void;
    /** Escape in an empty search box, to hand focus back. */
    ondone?: () => void;
  } = $props();

  let fetching = $derived(!!fetchSteps?.some((s) => s.state === "wait" || s.state === "busy"));
  const FETCH_ICON = { wait: "·", ok: "✓", bad: "!", skip: "–", busy: "" } as const;
  /** The time now, ticking while a fetch is under way, for how long each step has taken. */
  let now = $state(Date.now());
  $effect(() => {
    if (!fetching) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  let hasNr = $derived(contest.exchange.includes("serial"));
  let hasExch = $derived(contest.exchange.includes("number") || contest.exchange.includes("text"));
  let hasLoc = $derived(contest.exchange.includes("locator"));
  let hasRework = $derived(contest.rework.kind !== "never");
  /** A contest with QTC traffic (WAE) has a Series column: QSO, or the QTC and its series. */
  let hasQtc = $derived((contest.scoring.qtc_points ?? 0) > 0);
  const seriesText = (r: QsoRow) => (r.qtc ? `${r.qtc.direction}QTC ${r.qtc.series}`.trim() : "QSO");
  /** A QTC row has the time of the contact reported in place of the sent exchange, and its call and serial in place of the received one. */
  const sentOf = (r: QsoRow) => (r.qtc ? r.qtc.time : null);
  /** Each year's first contact (UTC), marked in the log. */
  let firstOfYear = $derived.by(() => {
    const first = new Map<number, QsoRow>();
    for (const r of rows) {
      if (r.qtc) continue;
      const y = new Date(r.time).getUTCFullYear();
      const was = first.get(y);
      if (!was || r.time < was.time) first.set(y, r);
    }
    return new Set([...first.values()].map((r) => r.id));
  });
  const rcvdOf = (r: QsoRow) => (r.qtc ? `${r.qtc.call} ${r.qtc.serial}`.trim() : null);
  let general = $derived(contest.general);
  /** Who made each contact: shown once the log is shared, is a multi-operator entry, or any contact says who made it
   * (from a shared log, or imported). */
  let showOperator = $derived(!!hostCall || multiOp || rows.some((r) => !!r.operator));
  /** A contact that doesn't say is the host's on a shared log, otherwise this station's. */
  const operatorOf = (r: QsoRow) => r.operator || hostCall || ownCall;
  // Each row's numbered wrapper is kept while the row and its number stay the
  // same, so after a change Svelte only redraws the rows that differ, not all of them.
  const wrappers = new WeakMap<QsoRow, { r: QsoRow; n: number }>();
  let newestFirst = $derived.by(() => {
    const out = new Array<{ r: QsoRow; n: number }>(rows.length);
    for (let i = rows.length - 1, j = 0; i >= 0; i--, j++) {
      const r = rows[i];
      let w = wrappers.get(r);
      if (!w || w.n !== i + 1) {
        w = { r, n: i + 1 };
        wrappers.set(r, w);
      }
      out[j] = w;
    }
    return out;
  });

  let search = $state("");
  let searchBox: HTMLInputElement;
  let query = $derived(search.trim().toUpperCase());
  let typed = $derived(callFilter.trim().toUpperCase());
  let dated = $derived(general && !!(range.from || range.to));

  /** A general log also finds countries and names, e.g. "japan". */
  function matches(r: QsoRow): boolean {
    if (r.call.toUpperCase().includes(query)) return true;
    return general && [r.country ?? "", r.name].some((x) => x.toUpperCase().includes(query));
  }

  /** Each row's call in capitals, worked out once per change to the log rather than on every
   * key typed: a big log is otherwise tens of thousands of new strings a keystroke. */
  let upperCalls = $derived(newestFirst.map(({ r }) => r.call.toUpperCase()));

  // Numbered before filtering, so a match keeps its place in the log.
  let matching = $derived.by(() => {
    if (!typed && !query && !dated) return newestFirst;
    const inRange = dated ? rangeTest(range) : null;
    const calls = upperCalls;
    return newestFirst.filter(
      ({ r }, i) => (!typed || calls[i].includes(typed)) && (!query || matches(r)) && (!inRange || inRange(r.time)),
    );
  });

  /** The right-click menu: which contact, where, and whether Delete was clicked once. */
  let menu = $state<{ row: QsoRow; x: number; y: number; confirming: boolean; many: boolean } | null>(null);
  let menuEl: HTMLDivElement | undefined = $state();

  function openMenu(e: MouseEvent, row: QsoRow) {
    e.preventDefault();
    // Keep it on screen near the window's right and bottom edges.
    menu = {
      row,
      x: Math.min(e.clientX, innerWidth - 200),
      y: Math.min(e.clientY, innerHeight - (onupload ? 230 : 90) - (onspot ? 30 : 0)),
      confirming: false,
      many: pickedSet.has(row.id) && picked.length > 1 && !!ondeleteMany,
    };
  }

  function closeMenu() {
    menu = null;
  }

  function menuEdit() {
    const row = menu!.row;
    closeMenu();
    editRow(row);
  }

  /** Read the contact before the menu closes: closing clears it, and reading it afterwards throws. */
  function menuTurn() {
    const row = menu!.row;
    closeMenu();
    turnToCall(row.call, row.rcvd_locator);
  }

  /** The spot box, to see the spot and add a comment before it goes to everyone on the cluster. */
  function menuSpot() {
    const row = menu!.row;
    closeMenu();
    onspot?.(row);
  }

  function menuUpload(sending: QsoRow[], to: "qrz" | "clublog" | "lotw" | "eqsl") {
    closeMenu();
    onupload?.(sending, to);
  }

  /** The first click asks, the second deletes. */
  function menuDelete() {
    if (!menu!.confirming) {
      menu!.confirming = true;
      return;
    }
    const row = menu!.row;
    const many = menu!.many;
    closeMenu();
    if (many) deletePicked();
    else ondelete(row);
  }

  function onWindowPointerdown(e: PointerEvent) {
    if (menu && !menuEl?.contains(e.target as Node)) closeMenu();
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (menu && e.key === "Escape") {
      e.preventDefault();
      closeMenu();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f" && !document.querySelector("[role=dialog]")) {
      e.preventDefault();
      searchBox.focus();
      searchBox.select();
    }
  }

  /** Escape clears the search, and a second Escape goes back to the entry line. */
  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    if (search) search = "";
    else ondone?.();
  }

  type SortValue = string | number | null;
  interface Column {
    key: string;
    label: string;
    num?: boolean;
    /** Fixed width, in general logs; columns without one share what's left. */
    width?: string;
    /** Left out in narrow windows. */
    optional?: boolean;
    /** What the column sorts by; null (no value) always sorts last. */
    value: (r: QsoRow, n: number) => SortValue;
  }

  /** Absolute re-work time for sorting; each cell owns its own countdown tick. */
  function reworkMs(r: QsoRow): number | null {
    return r.rework_at ? new Date(r.rework_at).getTime() : null;
  }

  const text = (s: string) => s.trim() || null;
  const exchange = (rst: string, nr: string, exch: string, loc: string) =>
    text([rst, hasNr ? nr : "", hasExch ? exch : "", hasLoc ? loc : ""].join(" "));

  function bandIndex(band: string): SortValue {
    const i = contest.bands.indexOf(band);
    return i < 0 ? text(band) : i;
  }

  function countryTitle(r: QsoRow): string {
    if (!r.country) return "";
    const zones = [r.cont, r.cqz ? `CQ ${r.cqz}` : "", r.ituz ? `ITU ${r.ituz}` : ""].filter(Boolean).join(" · ");
    return `${r.country} (DXCC ${r.dxcc})${zones ? ` · ${zones}` : ""}`;
  }

  /** Where a contact stands with LoTW: confirmed, uploaded and waiting, or not sent. */
  const lotwState = (r: QsoRow) =>
    r.lotw_rcvd.toUpperCase() === "Y" ? "cfm" : r.lotw_sent.toUpperCase() === "Y" ? "sent" : "";
  function lotwTitle(r: QsoRow): string {
    const s = lotwState(r);
    return s === "cfm" ? "LoTW: confirmed" : s === "sent" ? "LoTW: uploaded, not confirmed yet" : "LoTW: not uploaded";
  }
  /** Club Log has no confirmations of its own: it counts a QSL card or LoTW, as DXCC does. */
  const clublogState = (r: QsoRow) =>
    r.clublog_sent && (r.qsl_rcvd.toUpperCase() === "Y" || r.lotw_rcvd.toUpperCase() === "Y")
      ? "cfm"
      : r.clublog_sent
        ? "sent"
        : "";
  function clublogTitle(r: QsoRow): string {
    const s = clublogState(r);
    return s === "cfm" ? "Club Log: sent, confirmed by card or LoTW" : s === "sent" ? "Club Log: sent, not confirmed yet" : "Club Log: not sent";
  }
  const qrzState = (r: QsoRow) => (r.qrz_confirmed ? "cfm" : r.qrz_sent ? "sent" : "");
  function qrzTitle(r: QsoRow): string {
    const s = qrzState(r);
    return s === "cfm" ? "QRZ Logbook: confirmed" : s === "sent" ? "QRZ Logbook: in it, not confirmed yet" : "QRZ Logbook: not sent";
  }
  const eqslState = (r: QsoRow) =>
    r.eqsl_rcvd.toUpperCase() === "Y" ? "cfm" : r.eqsl_sent.toUpperCase() === "Y" ? "sent" : "";
  function eqslTitle(r: QsoRow): string {
    const s = eqslState(r);
    return s === "cfm"
      ? `eQSL: confirmed${r.eqsl_ag ? " (AG: the sender is Authenticity Guaranteed)" : ""}`
      : s === "sent"
        ? "eQSL: sent, not confirmed yet"
        : "eQSL: not sent";
  }
  const RANK = { cfm: 2, sent: 1, "": 0 };
  /** For sorting the column: by LoTW, then Club Log, then QRZ, then eQSL; confirmed before sent before nothing. */
  const onlineRank = (r: QsoRow) => RANK[lotwState(r)] * 27 + RANK[clublogState(r)] * 9 + RANK[qrzState(r)] * 3 + RANK[eqslState(r)];

  let timeLabel = $derived(zoneLabel() === "UTC" ? "UTC" : "Local");
  /** Where the contact was, as a frequency in kHz, or its band when the frequency isn't known. */
  const freqText = (r: QsoRow) => (r.freq_khz ? r.freq_khz.toFixed(1) : r.band);
  // Below this window width the Comment column is left out, so Country and Name keep room.
  const WIDE = 1250;
  let windowWidth = $state(WIDE);
  let showComment = $derived(windowWidth >= WIDE);
  /** A summit activation: the other station's summit, for a summit-to-summit contact, has a column of its own. */
  let summits = $derived(contest.number_rules === "sota");
  /** What a contact counted as, in a park or summit log, or an everyday log's hunted park or chased summit. */
  function roleOf(r: QsoRow): { text: string; title: string } {
    const rules = contest.number_rules;
    // A mistyped park or summit, a dupe: said here, as a general log has no status column.
    if (r.dupe) return { text: "Dupe", title: "Worked before on this band and mode today: it doesn't count again" };
    if (r.warning) return { text: "Check", title: r.warning };
    if (rules === "pota")
      return r.rcvd_exch.trim()
        ? { text: "P2P", title: `Park-to-park: you activating, them in ${r.rcvd_exch}` }
        : { text: "Activation", title: "You activating your park" };
    if (rules === "sota")
      return r.rcvd_exch.trim()
        ? { text: "S2S", title: `Summit-to-summit: you activating, them on ${r.rcvd_exch}` }
        : { text: "Activation", title: "You activating your summit" };
    const hunted = [r.park ? `park ${r.park}` : "", r.summit ? `summit ${r.summit}` : ""].filter(Boolean);
    return hunted.length ? { text: r.summit && !r.park ? "Chase" : "Hunt", title: `You working them in ${hunted.join(" and ")}` } : { text: "", title: "" };
  }
  /** The Role column: in park and summit logs, and in an everyday log once it has a hunted park or chased summit
   * (an everyday log of ordinary DX contacts would only show an empty column). */
  let showRole = $derived(
    contest.number_rules === "pota" || contest.number_rules === "sota" || (contest.general && rows.some((r) => r.park || r.summit)),
  );

  let generalColumns = $derived<Column[]>([
    { key: "time", label: timeLabel, width: "10rem", value: (r) => new Date(r.time).getTime() },
    { key: "call", label: "Call", width: "7rem", value: (r) => text(r.call) },
    { key: "freq", label: "Freq", width: "5.6rem", value: (r) => r.freq_khz ?? bandIndex(r.band) },
    { key: "mode", label: "Mode", width: "4.6rem", value: (r) => text(r.mode) },
    { key: "sent", label: "Sent", width: "4.4rem", value: (r) => text(r.sent_rst) },
    { key: "rcvd", label: "Rcvd", width: "4.4rem", value: (r) => text(r.rcvd_rst) },
    ...(summits ? [{ key: "summit", label: "Their summit", width: "8.6rem", value: (r: QsoRow) => text(r.rcvd_exch) }] : []),
    ...(showRole ? [{ key: "role", label: "Role", width: "6.6rem", value: (r: QsoRow) => text(roleOf(r).text) }] : []),
    { key: "prefix", label: "Prefix", width: "4.6rem", value: (r) => text(wpxPrefix(r.call)) },
    // Country and Name sized for what they hold; the comment, last, takes what's left
    // (or Name does, in a window too narrow for comments).
    { key: "country", label: "Country", width: "11rem", value: (r) => text(r.country ?? "") },
    { key: "name", label: "Name", width: showComment ? "13rem" : undefined, value: (r) => text(r.name) },
    { key: "online", label: "LoTW·CL·QRZ·eQSL", width: "9.2rem", value: (r) => onlineRank(r) },
    { key: "comment", label: "Comment", optional: true, value: (r) => text(r.comment) },
    ...(showOperator ? [{ key: "operator", label: "Op", width: "5.5rem", value: (r: QsoRow) => operatorOf(r) }] : []),
  ]);

  let contestColumns = $derived<Column[]>([
    { key: "time", label: timeLabel, width: "10rem", value: (r) => new Date(r.time).getTime() },
    // In the contest's band order (160m before 80m), not alphabetical.
    { key: "band", label: "Band", width: "4.4rem", value: (r) => bandIndex(r.band) },
    { key: "mode", label: "Mode", width: "4.6rem", value: (r) => text(r.mode) },
    { key: "call", label: "Call", width: "7rem", value: (r) => text(r.call) },
    ...(hasQtc ? [{ key: "series", label: "Series", width: "7.5rem", value: (r: QsoRow) => seriesText(r) }] : []),
    ...(hasRework ? [{ key: "rework", label: "Again in", width: "6.5rem", value: reworkMs }] : []),
    { key: "sent", label: "Sent", value: (r) => sentOf(r) ?? exchange(r.sent_rst, r.sent_nr, r.sent_exch, r.sent_locator) },
    { key: "rcvd", label: "Rcvd", value: (r) => rcvdOf(r) ?? exchange(r.rcvd_rst, r.rcvd_nr, r.rcvd_exch, r.rcvd_locator) },
    ...(hasLoc ? [{ key: "km", label: "km", num: true, width: "4.6rem", value: (r: QsoRow) => r.distance_km }] : []),
    { key: "pts", label: "Pts", num: true, width: "4rem", value: (r) => r.points },
    { key: "status", label: "Status", value: (r) => text(status(r).text) },
    ...(showOperator ? [{ key: "operator", label: "Op", width: "5.5rem", value: (r: QsoRow) => operatorOf(r) }] : []),
  ]);
  /** Column widths the user has dragged (px), kept separately for general and contest logs. */
  let widthsKey = $derived(`qsoxchange.columns.${general ? "general" : "contest"}`);
  let widths = $state<Record<string, number>>({});
  $effect(() => {
    try {
      widths = JSON.parse(localStorage.getItem(widthsKey) ?? "{}") ?? {};
    } catch {
      widths = {};
    }
  });

  function saveWidths() {
    try {
      localStorage.setItem(widthsKey, JSON.stringify(widths));
    } catch {
      // Not stored: the widths last until the app closes.
    }
  }

  function startResize(e: PointerEvent, key: string) {
    e.preventDefault();
    e.stopPropagation();
    const grip = e.currentTarget as HTMLElement;
    const th = grip.parentElement as HTMLElement;
    grip.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startW = th.getBoundingClientRect().width;
    const move = (m: PointerEvent) => {
      widths = { ...widths, [key]: Math.max(36, Math.round(startW + m.clientX - startX)) };
    };
    const up = () => {
      grip.removeEventListener("pointermove", move);
      grip.removeEventListener("pointerup", up);
      saveWidths();
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up);
  }

  function resetWidth(key: string) {
    const { [key]: _, ...rest } = widths;
    widths = rest;
    saveWidths();
  }

  let columns = $derived(
    general ? generalColumns.filter((c) => !c.optional || showComment) : contestColumns,
  );

  /** The sorted column and direction; null keeps the log's newest-first order. */
  let sort = $state<{ key: string; dir: 1 | -1 } | null>(null);

  /** Each click on a header goes ascending, descending, then back to log order. */
  function toggleSort(key: string) {
    if (sort?.key !== key) sort = { key, dir: 1 };
    else if (sort.dir === 1) sort = { key, dir: -1 };
    else sort = null;
  }

  // Numbers inside text compare as numbers, so "59 9" sorts before "59 10".
  const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

  function compare(a: SortValue, b: SortValue): number {
    if (typeof a === "number" && typeof b === "number") return a - b;
    if (typeof a === "number") return -1;
    if (typeof b === "number") return 1;
    return collator.compare(a ?? "", b ?? "");
  }

  let shown = $derived.by(() => {
    const col = sort && columns.find((c) => c.key === sort!.key);
    if (!sort || !col) return matching;
    const dir = sort.dir;
    // A stable sort, so equal values and rows with no value keep the newest-first order.
    return [...matching].sort((a, b) => {
      const va = col.value(a.r, a.n);
      const vb = col.value(b.r, b.n);
      if (va === null || vb === null) return (va === null ? 1 : 0) - (vb === null ? 1 : 0);
      return compare(va, vb) * dir;
    });
  });

  // Only the rows on screen (and a few either side) are drawn, with blank space
  // standing in for the rest, so a log of 20,000 contacts scrolls as smoothly as 200.
  const OVERSCAN = 12;
  let wrapEl = $state<HTMLElement>();
  let scrollTop = $state(0);
  let viewH = $state(600);
  /** Every row is the same height; measured from the first one drawn. */
  let rowH = $state(24);
  let headH = $state(28);
  let start = $derived(Math.max(0, Math.floor((scrollTop - headH) / rowH) - OVERSCAN));
  let end = $derived(Math.min(shown.length, Math.ceil((scrollTop + viewH - headH) / rowH) + OVERSCAN));
  let visible = $derived(shown.slice(start, end));

  // A new search, call or sort starts again from the newest.
  $effect(() => {
    query;
    typed;
    range.from;
    range.to;
    sort;
    if (wrapEl) wrapEl.scrollTop = 0;
    scrollTop = 0;
  });

  // Far down the log: a button back to the top, which in log order is the newest contact.
  let farDown = $derived(scrollTop > viewH * 1.5);
  function toTop() {
    if (wrapEl) wrapEl.scrollTop = 0;
    scrollTop = 0;
  }
  /** Back to the log's own order, newest first, at the top. */
  function toLatest() {
    sort = null;
    toTop();
  }

  let scrollFrame = 0;
  function onscroll() {
    closeMenu();
    // At most once a frame.
    if (scrollFrame || !wrapEl) return;
    scrollFrame = requestAnimationFrame(() => {
      scrollFrame = 0;
      scrollTop = wrapEl?.scrollTop ?? 0;
    });
  }

  // Measure the real row and header heights, which follow the font size.
  $effect(() => {
    visible;
    columns;
    const row = wrapEl?.querySelector<HTMLElement>("tbody tr[data-row]");
    const head = wrapEl?.querySelector<HTMLElement>("thead");
    if (row && Math.abs(row.getBoundingClientRect().height - rowH) > 0.05) rowH = row.getBoundingClientRect().height;
    if (head && Math.abs(head.getBoundingClientRect().height - headH) > 0.05) headH = head.getBoundingClientRect().height;
  });

  // A contact you've clicked is selected: the arrows move it one contact at a
  // time, Enter edits it, and Delete removes it (asking first, as the right-click
  // menu does). Rows far off screen aren't drawn, so this is kept by id.
  let selectedId = $state<number | null>(null);
  /** Every contact selected: Ctrl or Cmd click adds one, Shift click or Shift and the arrows a run of them. */
  let picked = $state<number[]>([]);
  let pickedSet = $derived(new Set(picked));
  /** Where a Shift selection starts from. */
  let anchorId = $state<number | null>(null);
  /** Delete has been pressed once for the selection, and asks again. */
  let armedMany = $state(false);
  let armedId = $state<number | null>(null);
  let armTimer: ReturnType<typeof setTimeout> | undefined;
  let selectedIndex = $derived(selectedId == null ? -1 : shown.findIndex(({ r }) => r.id === selectedId));
  let armedCall = $derived(armedId == null ? "" : (shown.find(({ r }) => r.id === armedId)?.r.call ?? ""));

  /** The contacts from `a` to `b` in the order shown, either way round. */
  function runBetween(a: number, b: number): number[] {
    const i = shown.findIndex(({ r }) => r.id === a);
    const j = shown.findIndex(({ r }) => r.id === b);
    if (i < 0 || j < 0) return [b];
    return shown.slice(Math.min(i, j), Math.max(i, j) + 1).map(({ r }) => r.id);
  }

  function selectRow(row: QsoRow, e?: MouseEvent) {
    disarm();
    if (e?.shiftKey && anchorId != null) {
      picked = runBetween(anchorId, row.id);
    } else if (e && (e.ctrlKey || e.metaKey)) {
      picked = pickedSet.has(row.id) ? picked.filter((id) => id !== row.id) : [...picked, row.id];
      anchorId = row.id;
    } else {
      picked = [row.id];
      anchorId = row.id;
    }
    selectedId = row.id;
    wrapEl?.focus({ preventScroll: true });
  }

  /** The contacts picked, as they are in the log. */
  let pickedRows = $derived(rows.filter((r) => pickedSet.has(r.id)));

  /** The first press asks, the second deletes the whole selection. */
  function deletePicked() {
    if (picked.length < 2 || !ondeleteMany) return;
    if (!armedMany) {
      armedMany = true;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armedMany = false), 5000);
      return;
    }
    disarm();
    ondeleteMany(pickedRows);
    picked = [];
    anchorId = null;
    selectedId = null;
  }

  // Contacts that are gone (deleted, or another log) leave the selection.
  $effect(() => {
    if (!picked.length) return;
    const have = new Set(rows.map((r) => r.id));
    const keep = picked.filter((id) => have.has(id));
    if (keep.length !== picked.length) picked = keep;
  });

  function disarm() {
    armedId = null;
    armedMany = false;
    clearTimeout(armTimer);
  }

  /** Scroll so the row at `i` is fully in view, below the sticky header. */
  function reveal(i: number) {
    if (!wrapEl) return;
    const top = i * rowH;
    const bottom = top + rowH;
    const room = viewH - headH;
    if (top < wrapEl.scrollTop) wrapEl.scrollTop = top;
    else if (bottom > wrapEl.scrollTop + room) wrapEl.scrollTop = bottom - room;
    scrollTop = wrapEl.scrollTop;
  }

  /** The first Delete asks, the second removes, and the next contact is selected. */
  function requestDelete(row: QsoRow, i: number) {
    if (armedId !== row.id) {
      armedId = row.id;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armedId = null), 5000);
      return;
    }
    disarm();
    const next = shown[i + 1] ?? shown[i - 1];
    ondelete(row);
    selectedId = next ? next.r.id : null;
  }

  function onrowkeys(e: KeyboardEvent) {
    // Ctrl or Cmd and A selects every contact shown.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "a") {
      e.preventDefault();
      picked = shown.map(({ r }) => r.id);
      anchorId = shown[0]?.r.id ?? null;
      selectedId = shown.at(-1)?.r.id ?? null;
      disarm();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const n = shown.length;
    if (!n) return;
    const page = Math.max(1, Math.floor((viewH - headH) / rowH) - 1);
    // With nothing selected yet, start from the first row in view.
    const first = Math.min(n - 1, Math.max(0, Math.ceil((wrapEl?.scrollTop ?? 0) / rowH)));
    let i = selectedIndex;
    switch (e.key) {
      case "ArrowDown":
        i = i < 0 ? first : Math.min(n - 1, i + 1);
        break;
      case "ArrowUp":
        i = i < 0 ? first : Math.max(0, i - 1);
        break;
      case "PageDown":
        i = Math.min(n - 1, (i < 0 ? first : i) + page);
        break;
      case "PageUp":
        i = Math.max(0, (i < 0 ? first : i) - page);
        break;
      case "Home":
        i = 0;
        break;
      case "End":
        i = n - 1;
        break;
      case "Enter":
        if (i >= 0) {
          e.preventDefault();
          editRow(shown[i].r);
        }
        return;
      case "Delete":
      case "Backspace":
        if (picked.length > 1 && ondeleteMany) {
          e.preventDefault();
          deletePicked();
          return;
        }
        if (i >= 0) {
          e.preventDefault();
          requestDelete(shown[i].r, i);
        }
        return;
      case "Escape":
        e.preventDefault();
        if (armedId != null || armedMany) disarm();
        else if (picked.length > 1) picked = selectedId != null ? [selectedId] : [];
        else {
          selectedId = null;
          picked = [];
          ondone?.();
        }
        return;
      default:
        return;
    }
    e.preventDefault();
    selectedId = shown[i].r.id;
    if (e.shiftKey && anchorId != null) {
      picked = runBetween(anchorId, shown[i].r.id);
    } else {
      picked = [shown[i].r.id];
      anchorId = shown[i].r.id;
    }
    disarm();
    reveal(i);
  }

  function sortTitle(c: Column) {
    if (sort?.key !== c.key) return `Sort by ${c.label}`;
    return sort.dir === 1
      ? `Sorted by ${c.label}, ascending. Click for descending`
      : `Sorted by ${c.label}, descending. Click for log order`;
  }

  function status(r: QsoRow): { text: string; cls: string; title: string } {
    if (r.invalid) return { text: "INVALID", cls: "bad", title: r.invalid };
    if (r.dupe) return { text: "DUPE", cls: "bad", title: "Duplicate contact" };
    if (r.warning) return { text: "CHECK", cls: "warn", title: r.warning };
    if (r.new_mult) return { text: `MULT ${r.mult}`, cls: "mult", title: "New multiplier" };
    return { text: "", cls: "", title: "" };
  }

  /** A QTC isn't edited like a contact: it reports one. It can be deleted, and sent again. */
  function editRow(r: QsoRow) {
    // Another field logger's contact (shared in the field) is that device's to change.
    if (!r.qtc && !r.from_device) onedit(r);
  }

  function reworkTitle(r: QsoRow) {
    const per = contest.rework.per.includes("band") ? ` on ${r.band} ${r.mode}` : "";
    return `${r.call} can be worked again${per} at ${hhmm(r.rework_at!)}`;
  }

  function points(p: number) {
    return p % 1 ? p.toFixed(1) : p.toFixed(0);
  }
</script>

<svelte:window
  onkeydown={onWindowKeydown}
  onpointerdown={onWindowPointerdown}
  onblur={closeMenu}
  onresize={closeMenu}
  bind:innerWidth={windowWidth}
/>

<div class="log">
  <div class="search">
    <input
      bind:this={searchBox}
      bind:value={search}
      onkeydown={onSearchKeydown}
      class="mono"
      type="search"
      placeholder="Search log"
      aria-label={general ? "Search the log by callsign, country or name" : "Search the log by callsign"}
      title="Find a {general ? 'callsign, country or name' : 'callsign'} in the log (Ctrl+F / ⌘F). Esc clears."
      spellcheck="false"
      autocomplete="off"
    />
    {#if general}
      <label class="date">
        From
        <input type="date" bind:value={range.from} max={range.to || undefined} title="Show contacts from this date ({zoneLabel()})" />
      </label>
      <label class="date">
        To
        <input type="date" bind:value={range.to} min={range.from || undefined} title="Show contacts up to this date ({zoneLabel()})" />
      </label>
      {#if dated}
        <button class="clear" onclick={() => (range = { from: "", to: "" })} title="Show all dates">Clear dates</button>
      {/if}
      {#if onfetch}
        <button
          class="clear"
          onclick={onfetch}
          disabled={fetching}
          title="Fetch confirmations from LoTW, Club Log and the QRZ Logbook, one after another, and mark the contacts they confirm"
        >
          {fetching ? "Fetching…" : "Fetch confirmations"}
        </button>
      {/if}
    {/if}
    {#if picked.length > 1}
      <span class="picked">{picked.length.toLocaleString()} selected</span>
      {#if ondeleteMany}
        <button class="clear danger" class:confirming={armedMany} onclick={deletePicked} title="Delete the selected contacts">
          {armedMany ? `Click again to delete ${picked.length}` : `Delete ${picked.length}`}
        </button>
      {/if}
      <button class="clear" onclick={() => ((picked = selectedId != null ? [selectedId] : []), disarm())}>Clear</button>
    {/if}
    {#if armedMany}
      <span class="armed" role="alert">Press Delete again to remove {picked.length} contacts · Esc cancels</span>
    {:else if armedCall}
      <span class="armed" role="alert">Press Delete again to remove {armedCall} · Esc cancels</span>
    {/if}
    {#if query || dated || typed}
      <span class="count">{matching.length.toLocaleString()} of {rows.length.toLocaleString()}</span>
    {/if}
    {#if uploadStatus}
      {@const known = uploadStatus.total != null && uploadStatus.total > 0}
      <span class="upload {uploadStatus.state}" role="status" aria-live="polite" title={uploadStatus.text}>
        {#if uploadStatus.state === "busy"}<span class="spin" aria-hidden="true"></span>{:else}<b aria-hidden="true">{uploadStatus.state === "ok" ? "✓" : "!"}</b>{/if}
        <span class="utext">{uploadStatus.text}</span>
        {#if uploadStatus.state === "busy"}
          <span class="ubar" class:sliding={!known} aria-hidden="true">
            <i style:width={known ? `${(uploadStatus.done! / uploadStatus.total!) * 100}%` : undefined}></i>
          </span>
          {#if known}<span class="ucount">{uploadStatus.done} of {uploadStatus.total}</span>{/if}
        {:else if onuploadclose}
          <button class="uclose" onclick={onuploadclose} aria-label="Dismiss">✕</button>
        {/if}
      </span>
    {/if}
  </div>
  {#if fetchSteps}
    <div class="fetch" role="status" aria-live="polite" aria-label="Fetching confirmations">
      {#each fetchSteps as s (s.source)}
        {@const secs = s.started ? Math.max(0, Math.round(((s.ended ?? now) - s.started) / 1000)) : null}
        <div class="fstep {s.state}">
          <span class="ficon" aria-hidden="true">
            {#if s.state === "busy"}<span class="spin"></span>{:else}{FETCH_ICON[s.state]}{/if}
          </span>
          <b>{s.name}</b>
          <span class="ftext" title={s.text}>{s.text}</span>
          {#if secs != null}<span class="ftime">{secs}s</span>{/if}
        </div>
      {/each}
      {#if !fetching && onfetchclose}
        <button class="uclose fclose" onclick={onfetchclose} aria-label="Dismiss">✕</button>
      {/if}
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="wrap"
    role="group"
    tabindex="0"
    aria-label="Log. Click a contact; arrow keys move between contacts, Enter edits, Delete removes."
    bind:this={wrapEl}
    bind:clientHeight={viewH}
    {onscroll}
    onkeydown={onrowkeys}
  >
    <table class="fit">
      <colgroup>
        {#each columns as c (c.key)}<col style:width={widths[c.key] ? `${widths[c.key]}px` : c.width} />{/each}
      </colgroup>
      <thead>
        <tr>
          {#each columns as c (c.key)}
            {@const dir = sort?.key === c.key ? sort.dir : 0}
            <th class:num={c.num} aria-sort={dir === 1 ? "ascending" : dir === -1 ? "descending" : "none"}>
              <button class="sort" onclick={() => toggleSort(c.key)} title={sortTitle(c)}>
                {c.label}<span class="arrow">{dir === 1 ? "▲" : dir === -1 ? "▼" : "↕"}</span>
              </button>
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <span
                class="grip"
                title="Drag to resize; double-click for the usual width"
                onpointerdown={(e) => startResize(e, c.key)}
                ondblclick={() => resetWidth(c.key)}
              ></span>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#if start > 0}
          <tr class="pad" aria-hidden="true"><td colspan={columns.length} style:height="{start * rowH}px"></td></tr>
        {/if}
        {#each visible as { r, n }, k (r.id)}
          {@const s = status(r)}
          <tr
            data-row
            class:stripe={(start + k) % 2 === 1}
            class:dim={r.dupe || !!r.invalid}
            class:theirs={!!r.from_device}
            class:qtc={!!r.qtc}
            onmousedown={(e) => e.shiftKey && e.preventDefault()}
            class:hl={highlight && r.call === highlight}
            class:menu-row={menu?.row.id === r.id}
            class:sel={pickedSet.has(r.id) || selectedId === r.id}
            onclick={(e) => selectRow(r, e)}
            ondblclick={() => editRow(r)}
            oncontextmenu={(e) => {
              // Right-clicking one of a selection keeps it, so the menu can delete all of them.
              if (!(pickedSet.has(r.id) && picked.length > 1)) selectRow(r);
              openMenu(e, r);
            }}
            title={r.from_device
              ? `Logged on ${r.from_device}: counted here for the activation and dupes, and sent home from there (change it there)`
              : "Click to select, then ↑ ↓ to move, Enter to edit, Delete to remove · Ctrl or Cmd click and Shift click select several · double-click to edit · right-click for more"}
          >
            {#if general}
              <td class="mono">{dateText(r.time)} {hhmm(r.time)}</td>
              <td class="mono call" title={r.call}>{r.call}{#if firstOfYear.has(r.id)}<span class="firstyear" title="Your first contact of {new Date(r.time).getUTCFullYear()}">🎆</span>{/if}</td>
              <td class="mono" title={r.band}>{freqText(r)}</td>
              <td title={r.mode}>{r.mode}</td>
              <td class="mono">{r.sent_rst}</td>
              <td class="mono">{r.rcvd_rst}</td>
              {#if summits}<td class="mono" title={r.rcvd_exch}>{r.rcvd_exch}</td>{/if}
              {#if showRole}
                {@const role = roleOf(r)}
                <td title={role.title}>{#if role.text}<span class="role {role.text.toLowerCase()}">{role.text}</span>{/if}</td>
              {/if}
              <td class="mono">{wpxPrefix(r.call)}</td>
              <td title={countryTitle(r)}>
                {#if r.new_dxcc}<span class="new" title="ATNO, an all-time new one: your first contact with {r.country}">ATNO</span>{/if}{r.country ?? ""}
              </td>
              <td title={r.name}>{r.name}</td>
              <td class="online">
                <span class="badge {lotwState(r)}" title={lotwTitle(r)}>L</span>
                <span class="badge {clublogState(r)}" title={clublogTitle(r)}>C</span>
                <span class="badge {qrzState(r)}" title={qrzTitle(r)}>Q</span>
                <span class="badge {eqslState(r)}" class:ag={r.eqsl_ag} title={eqslTitle(r)}>E</span>
              </td>
              {#if showComment}<td class="muted" title={r.comment}>{r.comment}</td>{/if}
              {#if showOperator}<td class="mono">{operatorOf(r)}</td>{/if}
            {:else}
              <td class="mono">{hhmm(r.time)}</td>
              <td>{r.band}</td>
              <td>{r.mode}</td>
              <td class="mono call">{r.call}</td>
              {#if hasQtc}<td class="series" class:qtcs={!!r.qtc}>{seriesText(r)}</td>{/if}
              {#if hasRework}
                <td>
                  {#if r.rework_at}
                    <Countdown at={r.rework_at} title={reworkTitle(r)} />
                  {/if}
                </td>
              {/if}
              <td class="mono">
                {#if r.qtc}{r.qtc.time}{:else}{r.sent_rst}{hasNr ? ` ${r.sent_nr}` : ""}{hasExch ? ` ${r.sent_exch}` : ""}{hasLoc
                    ? ` ${r.sent_locator}`
                    : ""}{/if}
              </td>
              <td class="mono">
                {#if r.qtc}{r.qtc.call} {r.qtc.serial}{:else}{r.rcvd_rst}{hasNr ? ` ${r.rcvd_nr}` : ""}{hasExch ? ` ${r.rcvd_exch}` : ""}{hasLoc
                    ? ` ${r.rcvd_locator}`
                    : ""}{/if}
              </td>
              {#if hasLoc}<td class="num">{r.distance_km != null ? r.distance_km.toFixed(0) : ""}</td>{/if}
              <td class="num">{points(r.points)}</td>
              <td class={s.cls} title={s.title}>{s.text}</td>
              {#if showOperator}<td class="mono">{operatorOf(r)}</td>{/if}
            {/if}
          </tr>
        {:else}
          <tr>
            <td colspan={columns.length} class="empty">
              {#if typed && rows.length}
                No previous contacts with {typed}.
              {:else if query && rows.length}
                No contacts match “{query}”{dated ? " between those dates" : ""}.
              {:else if dated && rows.length}
                No contacts between those dates.
              {:else}
                No contacts yet. Type a callsign above and press Enter.
              {/if}
            </td>
          </tr>
        {/each}
        {#if end < shown.length}
          <tr class="pad" aria-hidden="true"><td colspan={columns.length} style:height="{(shown.length - end) * rowH}px"></td></tr>
        {/if}
      </tbody>
    </table>
  </div>
  {#if farDown || (sort && scrollTop > 0)}
    <div class="jump">
      {#if sort}
        <button onclick={toTop} title="To the top of the list, in this sort">↑ Top</button>
        <button onclick={toLatest} title="Back to the log's own order, the newest contact first">Latest</button>
      {:else}
        <button onclick={toTop} title="To the newest contact, at the top (or Home, in the log)">↑ Latest</button>
      {/if}
    </div>
  {/if}
</div>

{#if menu}
  <div class="menu" role="menu" bind:this={menuEl} style:left="{menu.x}px" style:top="{menu.y}px">
    {#if !menu.many}<button role="menuitem" onclick={menuEdit}>Edit {menu.row.call}…</button>{/if}
    {#if !menu.many && rotator.status.set_up}
      <button role="menuitem" onclick={menuTurn}>Turn rotator to {menu.row.call}</button>
    {/if}
    {#if onspot && !menu.many}
      {@const f = menu.row.freq_khz}
      <button
        role="menuitem"
        onclick={menuSpot}
        title="Post this station to the DX cluster, for everyone on it to see: the spot box opens to add a comment first"
      >
        Spot {menu.row.call} on the cluster…
      </button>
    {/if}
    {#if onupload}
      {@const sending = menu.many ? pickedRows : [menu.row]}
      {@const what = menu.many ? `${sending.length} selected` : menu.row.call}
      <hr />
      <button role="menuitem" onclick={() => menuUpload(sending, "qrz")} title="Send to your QRZ Logbook, with the API key in Settings › QRZ.com">Upload {what} to QRZ Logbook</button>
      <button role="menuitem" onclick={() => menuUpload(sending, "clublog")} title="Send to Club Log, with the token in Settings › Club Log">Upload {what} to Club Log</button>
      <button role="menuitem" onclick={() => menuUpload(sending, "lotw")} title="Sign with TQSL and send to LoTW, with the Station Location in Settings › LoTW">Upload {what} to LoTW</button>
      <button role="menuitem" onclick={() => menuUpload(sending, "eqsl")} title="Send to eQSL, with the login in Settings › eQSL">Upload {what} to eQSL</button>
      <hr />
    {/if}
    <button role="menuitem" class="danger" class:confirming={menu.confirming} onclick={menuDelete}>
      {#if menu.many}
        {menu.confirming ? `Delete ${picked.length} contacts? Click to confirm` : `Delete ${picked.length} selected`}
      {:else}
        {menu.confirming ? `Delete ${menu.row.call}? Click to confirm` : `Delete ${menu.row.call}`}
      {/if}
    </button>
  </div>
{/if}

<style>
  .firstyear {
    margin-left: 0.35em;
    font-size: 0.85em;
  }
  .log {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
    height: 100%;
  }
  /* Back to the top: over the log's bottom right corner, clear of its scroll bar. */
  .jump {
    position: absolute;
    right: 22px;
    bottom: 12px;
    z-index: 3;
    display: flex;
    gap: 6px;
  }
  .jump button {
    padding: 4px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    border-color: var(--accent);
    color: var(--accent);
    background: var(--panel);
    box-shadow: 0 4px 12px rgb(0 0 0 / 0.4);
  }
  /* An upload from the log, in the search row: under way, then how it went. */
  .upload {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 1 1 auto;
    min-width: 0;
    font-size: 0.82rem;
    color: var(--fg);
  }
  .upload.ok b {
    color: var(--ok);
  }
  .upload.bad {
    color: var(--bad);
  }
  .utext {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .spin {
    flex: none;
    width: 12px;
    height: 12px;
    border: 2px solid color-mix(in srgb, var(--accent) 30%, transparent);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .ubar {
    flex: 0 0 120px;
    height: 6px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    overflow: hidden;
    position: relative;
  }
  .ubar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.25s ease-out;
  }
  /* How long isn't known (Club Log, LoTW): a stretch of the bar slides along it. */
  .ubar.sliding i {
    width: 35%;
    animation: slide 1.2s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin,
    .ubar.sliding i {
      animation: none;
    }
  }
  .ucount {
    flex: none;
    font-size: 0.78rem;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .uclose {
    all: unset;
    cursor: pointer;
    padding: 0 4px;
    color: var(--muted);
  }
  .uclose:hover,
  .uclose:focus-visible {
    color: var(--fg);
  }
  /* Fetching confirmations: a line for each service, under the search bar. */
  .fetch {
    position: relative;
    display: grid;
    gap: 2px;
    margin-top: 6px;
    padding: 6px 28px 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-size: 0.82rem;
  }
  .fstep {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .fstep b {
    flex: 0 0 6.5em;
  }
  .ficon {
    flex: 0 0 14px;
    display: flex;
    justify-content: center;
    font-weight: 700;
  }
  .ftext {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .ftime {
    flex: none;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .fstep.wait,
  .fstep.skip {
    color: var(--muted);
  }
  .fstep.ok .ficon {
    color: var(--ok);
  }
  .fstep.bad {
    color: var(--bad);
  }
  .fclose {
    position: absolute;
    top: 4px;
    right: 4px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .search input {
    width: 14em;
    text-transform: uppercase;
  }
  .search input::placeholder {
    text-transform: none;
  }
  .count {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .armed {
    margin-left: auto;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--bad);
  }
  .wrap:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: -2px;
  }
  .date {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .clear {
    font-size: 0.85rem;
    padding: 3px 8px;
  }
  /* General logs: fixed column widths so the table always fits, long text cut short. */
  table.fit {
    table-layout: fixed;
  }
  table.fit th,
  table.fit td {
    padding-left: 6px;
    padding-right: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .new {
    margin-right: 6px;
    padding: 0 5px;
    border: 1px solid var(--accent);
    border-radius: 8px;
    color: var(--accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .wrap {
    overflow: auto;
    flex: 1;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    background: var(--panel);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }
  .grip {
    position: absolute;
    top: 0;
    right: -3px;
    width: 7px;
    height: 100%;
    cursor: col-resize;
    z-index: 1;
    touch-action: none;
  }
  .grip:hover,
  .grip:active {
    background: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  th {
    position: sticky;
    top: 0;
    /* Above the rows scrolling under it: the faded LoTW·CL·QRZ badges make layers of their own. */
    z-index: 2;
    background: var(--panel-2);
    text-align: left;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--label);
    padding: 6px 8px;
    box-shadow: inset 0 -2px 0 color-mix(in srgb, var(--accent) 55%, var(--border));
  }
  td {
    padding: 3px 8px;
    border-top: 1px solid var(--border);
    white-space: nowrap;
  }
  /* The blank space standing in for rows that aren't drawn. */
  tr.pad td {
    padding: 0;
    border: 0;
    background: none;
  }
  tbody tr.stripe td {
    background: color-mix(in srgb, var(--panel-2) 45%, transparent);
  }
  /* As specific as the striping, so hover and highlights win on even rows too. */
  tbody tr:hover td {
    background: var(--hover);
    cursor: default;
  }
  tbody tr.hl td,
  tbody tr.menu-row td {
    background: var(--highlight);
  }
  /* The row the arrow keys are on. */
  .picked {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--accent);
  }
  tbody tr.sel td {
    background: color-mix(in srgb, var(--accent) 24%, var(--panel));
  }
  tbody tr.sel td:first-child {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  /* A QTC reports earlier contacts, so it reads as a little apart from them. */
  tr.qtc td {
    color: var(--muted);
  }
  td.series {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted);
  }
  td.series.qtcs {
    color: var(--accent);
  }
  tr.theirs td {
    opacity: 0.6;
    font-style: italic;
  }
  tr.dim td {
    opacity: 0.55;
  }
  .num {
    text-align: right;
  }
  .call {
    font-weight: 600;
  }
  .sort {
    all: unset;
    cursor: pointer;
    font: inherit;
    color: inherit;
    text-transform: inherit;
    white-space: nowrap;
  }
  .sort:hover,
  th:not([aria-sort="none"]) .sort {
    color: var(--fg);
  }
  .sort:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .arrow {
    margin-left: 4px;
    opacity: 0.8;
  }
  th[aria-sort="none"] .arrow {
    opacity: 0.4;
  }
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--bad);
    font-weight: 600;
  }
  .warn {
    color: var(--warn);
  }
  .mult {
    color: var(--accent);
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: 24px;
  }
  .menu {
    position: fixed;
    z-index: 20;
    min-width: 190px;
    display: flex;
    flex-direction: column;
    padding: 4px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.35);
  }
  .menu button {
    all: unset;
    padding: 5px 10px;
    border-radius: 4px;
    font-size: 0.88rem;
    cursor: pointer;
    white-space: nowrap;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--hover);
  }
  .menu .danger {
    color: var(--bad);
  }
  .menu hr {
    width: 100%;
    margin: 3px 0;
    border: none;
    border-top: 1px solid var(--border);
  }
  .menu .danger.confirming {
    background: var(--bad);
    color: var(--bg);
    font-weight: 600;
  }
  /* LoTW, Club Log and QRZ at a glance: dim when not sent, outlined when sent, blue when confirmed. */
  .online {
    white-space: nowrap;
  }
  .badge {
    display: inline-block;
    min-width: 1.1em;
    margin-right: 3px;
    padding: 0 3px;
    border: 1px solid transparent;
    border-radius: 3px;
    font-size: 0.7rem;
    font-weight: 700;
    line-height: 1.35;
    text-align: center;
    color: var(--muted);
    opacity: 0.35;
  }
  .badge.sent {
    opacity: 1;
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  .badge.cfm {
    opacity: 1;
    color: var(--panel);
    background: var(--cfm);
    border-color: var(--cfm);
  }
  /* An eQSL from an Authenticity Guaranteed station. */
  .badge.ag {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .role {
    display: inline-block;
    padding: 0 6px;
    border-radius: 8px;
    font-size: 0.75rem;
    font-weight: 600;
    line-height: 1.5;
    border: 1px solid currentColor;
  }
  .role.activation {
    color: var(--ok);
  }
  .role.p2p,
  .role.s2s {
    color: var(--accent);
  }
  .role.dupe,
  .role.check {
    color: var(--warn);
  }
  .role.hunt,
  .role.chase {
    color: var(--cfm);
  }
</style>
