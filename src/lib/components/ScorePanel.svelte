<script lang="ts" module>
  /** The general-log panels that can be popped out into windows of their own. */
  export type PanelId = "dxcc" | "bands" | "cluster" | "dxped" | "conditions" | "info" | "chat" | "map";
  export const PANEL_TITLES: Record<PanelId, string> = {
    dxcc: "DXCC countries",
    bands: "By band",
    cluster: "DX cluster",
    dxped: "DXpeditions",
    conditions: "Conditions",
    info: "Contest info",
    chat: "Chat",
    map: "World map",
  };
  /** Where the tiles' order is kept on this computer. */
  export const TILE_ORDER_KEY = "qsoxchange.tiles.order";

  /** A contest's end after its start: the time alone on the same day, with its date on another (a 48-hour contest
   * shown as 00:00 – 0000 looked as if it hadn't any length). */
  function untilEnd(from: Date, to: Date): string {
    const a = dateTimeText(from.toISOString());
    const b = dateTimeText(to.toISOString());
    return a.slice(0, 10) === b.slice(0, 10) ? hhmm(to.toISOString()) : b;
  }
</script>

<script lang="ts">
  import { assistedNote } from "$lib/contestinfo";
  import {
    dateText,
    dateTimeText,
    hhmm,
    isConfirmed,
    modeClass,
    zoneLabel,
    type CheckResult,
    type ChatConfig,
    type ClusterStatus,
    type ParkSpot,
    type DateRange,
    type HeardReport,
    type HeardStatus,
    type LogView,
    type Place,
    type QsoRow,
    type Spot,
    type ContestDef,
  } from "$lib/api";
  import { tileMax, tileMin, watch, within } from "$lib/tilemin";
  import ClusterPanel from "./ClusterPanel.svelte";
  import ContestPace from "./ContestPace.svelte";
  import MissingMults from "./MissingMults.svelte";
  import ContestGauges from "./ContestGauges.svelte";
  import DxpeditionPanel from "./DxpeditionPanel.svelte";
  import ContestsPanel from "./ContestsPanel.svelte";
  import OnOffPanel from "./OnOffPanel.svelte";
  import QsoValuePanel from "./QsoValuePanel.svelte";
  import PeriodCountdown from "./PeriodCountdown.svelte";
  import GrayLinePanel from "./GrayLinePanel.svelte";
  import NeedPlanDialog from "./NeedPlanDialog.svelte";
  import ChasePanel from "./ChasePanel.svelte";
  import PopOutButton from "./PopOutButton.svelte";
  import ActivationPanel from "./ActivationPanel.svelte";
  import ActivationToGo from "./ActivationToGo.svelte";
  import HeardYou from "./HeardYou.svelte";
  import SummitPanel from "./SummitPanel.svelte";
  import ParkCard from "./ParkCard.svelte";
  import ParkSpots from "./ParkSpots.svelte";
  import ChatPanel from "./ChatPanel.svelte";
  import RotatorPanel from "./RotatorPanel.svelte";
  import { rotator, watchRotator } from "$lib/rotator.svelte";
  import { hiddenKey, saveHidden, viewMode, VIEW_PRESET_HIDDEN, withLaterHidden, type ViewMode } from "$lib/viewmode.svelte";
  import { isWwff, parkRefs } from "$lib/exchange";
  import ConditionsPanel from "./ConditionsPanel.svelte";
  import InfoPanel from "./InfoPanel.svelte";
  import MapPanel from "./MapPanel.svelte";
  import ContestTiming from "./ContestTiming.svelte";

  let {
    view,
    check,
    rows,
    range,
    spots,
    clusterStatus,
    onspot,
    only,
    hidden = [],
    onpopout,
    clusterInMiddle = false,
    onclustermove,
    chat = null,
    stationCall = "",
    oncall,
    onaward,
    onopenings,
    ontimelapse,
    onyear,
    burst = null,
    band = "",
    onband,
    place = null,
    ownSpots = [],
    heard = [],
    heardStatus = null,
    onlookup,
    onsettings,
    onclusterlogin,
    onspotbox,
    alertSpotted = true,
    entryCall = "",
    onrotator,
    radioKhz = null,
    radioMode = null,
    onpark,
    onparkspot,
    shown = $bindable(0),
    strip = false,
    beside = false,
    middle = [],
    onmiddle,
    onmiddleorder,
    columns = [],
    widths = {},
    onwidth,
    heights = {},
    onheight,
    onparkspots,
    collapsed = false,
    contests = [],
    onstartcontest,
  }: {
    view: LogView;
    check: CheckResult | null;
    /** In general logs, the contacts within `range`. */
    rows: QsoRow[];
    range: DateRange;
    /** DX cluster spots and connection, shown in general logs. */
    spots: Spot[];
    clusterStatus: ClusterStatus;
    onspot: (spot: Spot) => void;
    /** Show just this panel, in a window of its own. */
    only?: PanelId;
    /** Panels popped out into windows of their own. */
    hidden?: PanelId[];
    onpopout?: (panel: PanelId) => void;
    /** The DX cluster is in the middle, beside the log: not in the side panels. */
    clusterInMiddle?: boolean;
    /** Move the DX cluster to the middle. */
    onclustermove?: () => void;
    /** The chat settings; no chat panel without them. */
    chat?: ChatConfig | null;
    stationCall?: string;
    /** A callsign clicked in the chat. */
    oncall?: (call: string) => void;
    /** Open the DXCC award's progress, from the DXCC tile. */
    /** Open the DXCC award; `missing`: at the countries worked but not confirmed. */
    onaward?: (missing?: boolean) => void;
    /** Open the chart of when the bands open, from the By band tile. */
    onopenings?: () => void;
    /** Replay the log on a world map, from the DXCC tile. */
    ontimelapse?: () => void;
    /** The year in review, from the DXCC tile. */
    onyear?: () => void;
    /** A country to burst on the map: a new one just logged. */
    burst?: { dxcc: number; big: boolean } | null;
    /** The band on the entry line, outlined in the conditions. */
    band?: string;
    /** A band clicked in the conditions: go there. */
    onband?: (band: string) => void;
    /** Where the call being entered is, for the info tile's gray line. */
    place?: Place | null;
    /** Spots of your own call, oldest first. */
    ownSpots?: Spot[];
    /** Stations that heard you, from the Reverse Beacon Network and PSK Reporter. */
    heard?: HeardReport[];
    heardStatus?: HeardStatus | null;
    /** Look a station up, from the cluster list. */
    onlookup?: (spot: Spot) => void;
    /** Open the DX cluster settings, from its tile. */
    onsettings?: () => void;
    /** Log in to the DX cluster as another name, after a clash with another program. */
    onclusterlogin?: (login: string) => void;
    onspotbox?: () => void;
    /** Mark your own callsign when it's spotted. */
    alertSpotted?: boolean;
    /** The callsign on the entry line, for the rotator to turn to. */
    entryCall?: string;
    /** Open the rotator settings, from its tile. */
    onrotator?: () => void;
    /** The radio's frequency, when it's connected (for a park activation's spot). */
    radioKhz?: number | null;
    /** The radio's own mode (USB, CW…), when it's connected: for spotting yourself. */
    radioMode?: string | null;
    /** A park activation: move to other parks. */
    onpark?: (parks: string) => void;
    /** A park spot clicked: tune to it and fill in its call and park. */
    onparkspot?: (spot: ParkSpot) => void;

    /** How many tiles the column is showing: none in Minimal leaves no column at all. */
    shown?: number;
    /** The row of tiles under the log, in the middle: only the tiles in `middle`, side by side. */
    strip?: boolean;
    /** The strip is beside the log, not under it (a contest log in a wide window): the DX cluster fills the top. */
    beside?: boolean;
    /** The tiles in the middle, under the log: left out of the side column. */
    middle?: string[];
    /** Move a tile to the middle (true) or back to the side (false). */
    onmiddle?: (id: string, toMiddle: boolean) => void;
    /** The row under the log as columns of tiles, top to bottom: rearranged by dragging. */
    columns?: string[][];
    /** The columns rearranged. */
    onmiddleorder?: (columns: string[][]) => void;
    /** Each column's width in the row (by its top tile), where it's been dragged. */
    widths?: Record<string, number>;
    /** A tile's width dragged (null: back to sharing). */
    onwidth?: (id: string, width: number | null) => void;
    /** Each tile's height in the row, where its bottom edge has been dragged. */
    heights?: Record<string, number>;
    /** A tile's height dragged (null: back to its own). */
    onheight?: (id: string, height: number | null) => void;
    /** Whether the Park spots tile is showing in this panel, for the entry line's park lookup. */
    onparkspots?: (shown: boolean) => void;
    /** Out of sight altogether (Minimal, with nothing to show), but still there, so Chat stays connected. */
    collapsed?: boolean;
    /** Every contest QSOXchange knows, for the contests on now and coming up. */
    contests?: ContestDef[];
    /** Open New log on a contest, at a running of it. */
    onstartcontest?: (contest: ContestDef, start: Date) => void;
  } = $props();

  watchRotator();
  // Headings are worked out from this log's station.
  $effect(() => {
    if (view.setup.station.locator) rotator.home = view.setup.station.locator;
  });

  const shows = (p: PanelId) => (only ? only === p : !hidden.includes(p));
  const pop = (p: PanelId) => (onpopout && !only ? () => onpopout(p) : undefined);

  let general = $derived(view.contest.general);

  interface Tally {
    qsos: number;
    worked: Set<number>;
    confirmed: Set<number>;
  }

  const tally = (): Tally => ({ qsos: 0, worked: new Set(), confirmed: new Set() });

  /** Countries worked and confirmed in `rows`: overall, by band and by mode class. */
  let dx = $derived.by(() => {
    const all = tally();
    const bands = new Map<string, Tally>();
    const classes = new Map<string, Tally>();
    for (const r of rows) {
      const ts = [all, bands.get(r.band) ?? tally(), classes.get(modeClass(r.mode)) ?? tally()];
      bands.set(r.band, ts[1]);
      classes.set(modeClass(r.mode), ts[2]);
      for (const t of ts) {
        t.qsos++;
        if (r.dxcc == null) continue;
        t.worked.add(r.dxcc);
        if (isConfirmed(r)) t.confirmed.add(r.dxcc);
      }
    }
    const order = view.contest.bands;
    return {
      all,
      bands: [...bands].sort(([a], [b]) => order.indexOf(a) - order.indexOf(b)),
      classes: (["PH", "CW", "DG"] as const).filter((c) => classes.has(c)).map((c) => [c, classes.get(c)!] as const),
    };
  });

  const CLASS_NAME = { PH: "Phone", CW: "CW", DG: "Data" };

  let rangeText = $derived(
    range.from && range.to
      ? `${range.from} to ${range.to}`
      : range.from
        ? `Since ${range.from}`
        : range.to
          ? `Up to ${range.to}`
          : "All dates",
  );

  let start = $derived(new Date(view.setup.start));
  let end = $derived(new Date(start.getTime() + view.contest.duration_minutes * 60_000));
  let usesMults = $derived(!!view.contest.multiplier);
  // Contests scored per band list every band; only show the ones in use.
  let groups = $derived.by(() => {
    const used = view.score.groups.filter((g) => g.qsos > 0);
    return view.score.groups.length > 3 ? used : view.score.groups;
  });
  let sessions = $derived(
    view.contest.sessions.map((s) => ({
      from: start.getTime() + s.start_minute * 60_000,
      to: start.getTime() + (s.start_minute + s.minutes) * 60_000,
    })),
  );

  function fmt(n: number) {
    return n % 1 ? n.toFixed(1) : n.toLocaleString("en-AU");
  }

  // ---- The tiles' order: dragged by their titles, kept on this computer. ----
  type TileId =
    | "pota"
    | "sota"
    | "park"
    | "parkspots"
    | "dxcc"
    | "bands"
    | "info"
    | "conditions"
    | "map"
    | "score"
    | "time"
    | "contestBands"
    | "onoff"
    | "qsovalue"
    | "pace"
    | "missing"
    | "gauges"
    | "cluster"
    | "dxped"
    | "contests"
    | "grayline"
    | "chase"
    | "chat"
    | "rotator"
    | "previous";
  /** The order they come in until they're moved: general logs' tiles and contest logs' in one list. */
  const DEFAULT_ORDER: TileId[] = ["pota", "sota", "park", "parkspots", "dxcc", "bands", "info", "conditions", "grayline", "map", "rotator", "score", "time", "pace", "missing", "gauges", "contestBands", "onoff", "qsovalue", "cluster", "dxped", "contests", "chase", "chat", "previous"];

  function savedOrder(): TileId[] {
    try {
      const saved = JSON.parse(localStorage.getItem(TILE_ORDER_KEY) ?? "[]");
      const known = Array.isArray(saved) ? saved.filter((t): t is TileId => DEFAULT_ORDER.includes(t)) : [];
      // Tiles added since the order was saved go where they'd be by default.
      return [...new Set([...known, ...DEFAULT_ORDER.filter((t) => !known.includes(t))])];
    } catch {
      return [...DEFAULT_ORDER];
    }
  }
  let order = $state<TileId[]>(savedOrder());

  /** What each tile is called, to say which is hidden and to bring it back. */
  const TILE_NAMES: Record<TileId, string> = {
    pota: "Park activation",
    sota: "Summit activation",
    park: "Park",
    parkspots: "Park spots",
    dxcc: "DXCC countries",
    bands: "By band",
    info: "Contest info",
    conditions: "Conditions",
    map: "World map",
    score: "Contacts",
    time: "Contest time",
    contestBands: "By band (contest)",
    onoff: "On and off time",
    qsovalue: "QSO value",
    pace: "Pace",
    missing: "Missing mults",
    gauges: "Gauges",
    cluster: "DX cluster",
    dxped: "DXpeditions",
    contests: "Contests",
    grayline: "Gray line",
    chase: "Chase list",
    chat: "Chat",
    rotator: "Rotator",
    previous: "Worked before",
  };

  // ---- Tiles hidden from the column, kept on this computer for each view; brought back from the foot of the column. ----
  const known = (list: unknown): TileId[] => (Array.isArray(list) ? list.filter((t): t is TileId => DEFAULT_ORDER.includes(t)) : []);
  /** The view's own list, or its preset until it has one. */
  function savedHidden(mode: ViewMode): TileId[] {
    try {
      const saved = localStorage.getItem(hiddenKey(mode));
      return known(saved == null ? VIEW_PRESET_HIDDEN[mode] : withLaterHidden(mode, known(JSON.parse(saved))));
    } catch {
      return known(VIEW_PRESET_HIDDEN[mode]);
    }
  }
  let offMode = viewMode.mode;
  let off = $state<TileId[]>(savedHidden(offMode));
  // Another view: its own hidden tiles.
  $effect(() => {
    const mode = viewMode.mode;
    if (mode === offMode) return;
    offMode = mode;
    off = savedHidden(mode);
    expanded = null;
  });
  function setOff(next: TileId[]) {
    off = next;
    try {
      saveHidden(viewMode.mode, off);
    } catch {
      // Not kept: they stay hidden until QSOXchange closes.
    }
  }
  const hide = (id: TileId) => setOff([...off, id]);
  const restore = (id: TileId) => setOff(off.filter((t) => t !== id));

  /** A park activation log: the Park activation and Park tiles (see ActivationPanel and ParkCard). */
  let pota = $derived(view.contest.number_rules === "pota");
  /** A summit activation log: the Summit activation tile (see SummitPanel). */
  let sota = $derived(view.contest.number_rules === "sota");
  /** The parks worked in this log (park-to-park, or hunted), to mark a spot's park NEW. */
  let parksWorked = $derived(new Set(view.qsos.flatMap((q) => parkRefs(q.park || (pota ? q.rcvd_exch : "")))));
  const parkWorked = (reference: string) => parksWorked.has(reference);

  /** Whether a tile belongs here, for this log, hidden or not. */
  function available(t: TileId): boolean {
    switch (t) {
      case "pota":
      case "park":
        return !!pota && !only;
      case "sota":
        return !!sota && !only;
      // Hunting parks belongs to everyday logging and activations, not a contest.
      case "parkspots":
        return !!onparkspot && !only && (general || pota) && !sota;
      case "dxcc":
        return general && shows("dxcc");
      case "bands":
        return general && dx.bands.length > 0 && shows("bands");
      // Spots and DXpeditions are for search and pounce in a contest too.
      case "cluster":
        return !clusterInMiddle && shows(t);
      case "dxped":
        return shows(t);
      // The gray line with the countries you need: for DX, in an everyday log.
      case "grayline":
        return general && !only && !pota && !sota;
      // What's on, in any log: a contest heard on the air, or one to plan for.
      case "contests":
        return contests.some((c) => c.schedule?.length) && !only;
      // Chasing DX belongs to everyday logging.
      case "chase":
        return general && !only;
      case "info":
        return !general && shows("info");
      case "conditions":
      case "map":
        return shows(t);
      case "score":
      case "time":
        return !general && !only;
      case "contestBands":
        return !general && !only && view.score.by_band.length > 0;
      case "onoff":
        return !general && !only;
      // What a new multiplier is worth: where the score is the points times the multipliers.
      case "qsovalue":
        return !general && !only && !pota && !sota && view.contest.scoring.formula === "points_times_mults";
      // How the contest is going: for contests only, not park or summit activations.
      case "pace":
      case "missing":
      case "gauges":
        return !general && !only && !pota && !sota;
      case "chat":
        return !!chat?.enabled && shows("chat");
      case "rotator":
        return rotator.status.set_up && !only;
      case "previous":
        return !only && !!check?.previous.length;
    }
  }
  // A popped-out window shows its own panel whatever was hidden from the column.
  let tiles = $derived(
    strip
      ? (middle as TileId[]).filter((t) => order.includes(t) && available(t))
      : order.filter((t) => available(t) && (only || (!off.includes(t) && !middle.includes(t)))),
  );
  $effect(() => {
    if (!strip) shown = tiles.length;
  });
  // The side column and the row under the log each say whether the Park spots tile is in them.
  $effect(() => {
    onparkspots?.(tiles.includes("parkspots"));
    return () => onparkspots?.(false);
  });

  // ---- Double-click a tile's title: it fills the column; double-click again and it opens in a window of its own. ----
  /** The tile filling the column, the others kept (out of sight) so a map's view or a chat's connection isn't lost. */
  let expanded = $state<TileId | null>(null);
  /** The tiles that can open in a window of their own. */
  const POPPABLE: TileId[] = ["dxcc", "bands", "info", "conditions", "map", "cluster", "dxped", "chat"];
  // Gone from the column (hidden, popped out, another log): nothing to be expanded.
  $effect(() => {
    if (expanded && !tiles.includes(expanded)) expanded = null;
  });

  function headerDblclick(e: MouseEvent) {
    if (only) return;
    const target = e.target as HTMLElement;
    if (!target.closest("h3") || target.closest("button, input, select, a, label")) return;
    const id = target.closest<HTMLElement>("[data-tile]")?.dataset.tile as TileId | undefined;
    if (!id) return;
    if (expanded !== id) {
      expanded = id;
      return;
    }
    // The second double-click: out into a window, for the tiles that can be; the rest just shrink back.
    expanded = null;
    if (POPPABLE.includes(id)) onpopout?.(id as PanelId);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || !expanded || e.defaultPrevented) return;
    if ((e.target as HTMLElement | null)?.closest("input, textarea, select")) return;
    expanded = null;
  }
  /** What's drawn: the shown tiles, and Chat even when hidden, out of sight. Unmounted, it would close its connection
   * and drop you from the chat's online list; hidden, it stays connected but is quiet (see ChatPanel's `hidden`). The
   * others start afresh when they're shown again. */
  let mounted = $derived(
    only || strip ? tiles : order.filter((t) => available(t) && !middle.includes(t) && (t === "chat" || !off.includes(t))),
  );
  /** The hidden tiles that would be here otherwise: what can be brought back. */
  let restorable = $derived(only || strip ? [] : order.filter((t) => available(t) && off.includes(t) && !middle.includes(t)));
  /** What you need, country by country, in its own window. */
  let needPlanOpen = $state(false);

  /** The multipliers first worked on each band: the contacts that were a new multiplier. Empty in a contest without. */
  function bandMults(v: LogView): Map<string, number> {
    const m = new Map<string, number>();
    if (!v.contest.multiplier) return m;
    for (const q of v.qsos) if (q.new_mult && !q.dupe && !q.invalid) m.set(q.band, (m.get(q.band) ?? 0) + 1);
    return m;
  }
  /** The tiles that can go in the middle, under the log. */
  const MIDDLE_OK: TileId[] = ["pace", "missing", "gauges", "contestBands", "onoff", "qsovalue", "cluster"];

  let column = $state<HTMLElement>();
  /** The tile being dragged, and where it would go (an index in `tiles`). */
  let dragging = $state<TileId | null>(null);
  let dropAt = $state(0);
  /** Where the drop line is drawn, from the top of the column's content. */
  let dropY = $state(0);

  /** Each shown tile's box, in `tiles` order. */
  function boxes(): DOMRect[] {
    return tiles.map((t) => column?.querySelector(`[data-tile="${t}"]`)?.getBoundingClientRect() ?? new DOMRect());
  }

  /** Start dragging a tile by its title (not by a button or box in the title bar). */
  function grab(e: PointerEvent) {
    const target = e.target as HTMLElement;
    if (!target.closest("h3") || target.closest("button, input, select, a, label")) return;
    const id = target.closest<HTMLElement>("[data-tile]")?.dataset.tile as TileId | undefined;
    if (id) startDrag(e, id);
  }

  /** Drag tile `id` up or down the column; a line shows where it will go. */
  function startDrag(e: PointerEvent, id: TileId) {
    if (only || expanded || e.button !== 0 || !column) return;
    e.preventDefault();
    e.stopPropagation();
    const col = column;
    const startY = e.clientY;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - startY) < 5) return;
      moved = true;
      dragging = id;
      const rects = boxes();
      // Before the first tile whose middle is below the pointer.
      let at = rects.findIndex((r) => ev.clientY < r.top + r.height / 2);
      if (at < 0) at = rects.length;
      dropAt = at;
      const top = col.getBoundingClientRect().top - col.scrollTop;
      // Never above the column's top, where the line would be out of sight.
      dropY = Math.max(2, (at < rects.length ? rects[at].top - 6 : rects[rects.length - 1].bottom + 6) - top);
      // Near the column's top or bottom edge: scroll it, to drag past what's showing.
      const c = col.getBoundingClientRect();
      if (ev.clientY < c.top + 30) col.scrollTop -= 12;
      else if (ev.clientY > c.bottom - 30) col.scrollTop += 12;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (moved && dragging) moveTile(dragging, dropAt);
      dragging = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }

  // ---- The row under the log: columns of tiles. A tile dragged by its grip goes above or below another (stacked in
  // its column), or between columns (a column of its own); a column's right edge makes it wider or narrower. ----
  /** The columns with what's shown in them. */
  let stripColumns = $derived(columns.map((c) => (c as TileId[]).filter((t) => order.includes(t) && available(t))).filter((c) => c.length > 0));
  /** Where a dragged tile would go: into column `col` at `at`, or a new column before `col` (at null). */
  let stripDrop = $state<{ col: number; at: number | null; x: number; y: number; w: number } | null>(null);
  function startStripDrag(e: PointerEvent, id: TileId) {
    if (e.button !== 0 || !column) return;
    e.preventDefault();
    e.stopPropagation();
    const row = column;
    const start = { x: e.clientX, y: e.clientY };
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < 5) return;
      moved = true;
      dragging = id;
      const box = row.getBoundingClientRect();
      const cols = [...row.querySelectorAll<HTMLElement>(":scope > .col")].map((c) => c.getBoundingClientRect());
      let ci = cols.findIndex((c) => ev.clientX < c.right);
      if (ci < 0) {
        // Past the last column: a new one at the end.
        const last = cols[cols.length - 1];
        stripDrop = { col: cols.length, at: null, x: (last ? last.right + 6 : 0) - box.left, y: 0, w: 0 };
        return;
      }
      const c = cols[ci];
      // Near a column's left edge: a new column before it.
      if (ev.clientX < c.left + Math.min(40, c.width * 0.2)) {
        stripDrop = { col: ci, at: null, x: c.left - 6 - box.left, y: 0, w: 0 };
        return;
      }
      const tilesIn = [...row.querySelectorAll<HTMLElement>(`:scope > .col:nth-of-type(${ci + 1}) > .tile`)].map((t) => t.getBoundingClientRect());
      let at = tilesIn.findIndex((t) => ev.clientY < t.top + t.height / 2);
      if (at < 0) at = tilesIn.length;
      const y = at < tilesIn.length ? tilesIn[at].top - 6 : (tilesIn[tilesIn.length - 1]?.bottom ?? c.top) + 6;
      stripDrop = { col: ci, at, x: c.left - box.left, y: y - box.top, w: c.width };
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      const drop = stripDrop;
      if (moved && drop) {
        // Built on the columns as shown, then the id taken out of wherever it was.
        const target = stripColumns[drop.col];
        const next: string[][] = stripColumns.map((c) => c.filter((t) => t !== id));
        if (drop.at == null) {
          next.splice(drop.col, 0, [id]);
        } else {
          const before = target?.[drop.at];
          const col = next[drop.col];
          const i = before && before !== id ? col.indexOf(before) : before === id ? target.indexOf(id) : col.length;
          col.splice(i < 0 ? col.length : i, 0, id);
        }
        onmiddleorder?.(next.filter((c) => c.length > 0));
      }
      dragging = null;
      stripDrop = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }
  function dragHeight(e: PointerEvent, id: string) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const tile = (e.currentTarget as HTMLElement).parentElement!;
    const startY = e.clientY;
    const startH = tile.getBoundingClientRect().height;
    // No shorter than shows what matters in it, and no taller than shows all of it.
    const least = tileMin(tile);
    const most = Math.min(1600, tileMax(tile));
    const move = (ev: PointerEvent) => onheight?.(id, Math.round(Math.max(least, Math.min(most, startH + ev.clientY - startY))));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }
  // Each panel's limits, measured as its content loads and changes: no shorter than shows what matters in it, and no
  // taller than shows all of it. A height kept is drawn within them, and kept as it was chosen.
  let limits = $state<Record<string, { min: number; max: number }>>({});
  $effect(() => {
    if (!strip || !column) return;
    const row = column;
    return watch(row, () => {
      const next: Record<string, { min: number; max: number }> = {};
      let changed = false;
      for (const tile of row.querySelectorAll<HTMLElement>(".col > .tile[data-tile]")) {
        const id = tile.dataset.tile!;
        const min = tileMin(tile);
        const max = Math.max(min, tileMax(tile));
        next[id] = { min, max };
        if (limits[id]?.min !== min || limits[id]?.max !== max) changed = true;
      }
      if (changed || Object.keys(next).length !== Object.keys(limits).length) limits = next;
    });
  });
  function dragWidth(e: PointerEvent, key: string) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const col = (e.currentTarget as HTMLElement).parentElement!;
    const startX = e.clientX;
    const startW = col.getBoundingClientRect().width;
    const most = (column?.getBoundingClientRect().width ?? 1200) - 40;
    const move = (ev: PointerEvent) => onwidth?.(key, Math.round(Math.max(180, Math.min(most, startW + ev.clientX - startX))));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }

  /** Put tile `id` before the tile at `at` in `tiles` (or after the last), and keep the order. */
  function moveTile(id: TileId, at: number) {
    const before = tiles[at];
    if (before === id) return;
    const rest = order.filter((t) => t !== id);
    const i = before ? rest.indexOf(before) : -1;
    // Last among those showing: just after the last one showing, so hidden tiles keep their places.
    const last = tiles.filter((t) => t !== id).at(-1);
    rest.splice(i >= 0 ? i : last ? rest.indexOf(last) + 1 : rest.length, 0, id);
    order = rest;
    try {
      localStorage.setItem(TILE_ORDER_KEY, JSON.stringify(order));
    } catch {
      // Not kept: the order lasts until QSOXchange closes.
    }
  }
</script>

{#snippet tile(id: TileId)}
  {#if id === "pota" && pota}
    <ActivationToGo {view} />
    <ActivationPanel {view} {radioKhz} {radioMode} {onpark} />
    <HeardYou {view} />
  {:else if id === "sota" && sota}
    <ActivationToGo {view} />
    <SummitPanel {view} />
  {:else if id === "parkspots" && onparkspot}
    <ParkSpots {band} worked={parkWorked} onwork={onparkspot} prefer={sota ? "SOTA" : pota ? "POTA" : undefined} logId={view.path} />
  {:else if id === "park" && pota}
    <ParkCard references={parkRefs(view.setup.sent_number)} />
  {:else if id === "dxcc"}
    <section>
      <div class="head"><h3>DXCC countries</h3>{#if pop("dxcc")}<PopOutButton onclick={pop("dxcc")!} />{/if}</div>
      <div class="total">{dx.all.worked.size}</div>
      <p>
        <span class="ok">{dx.all.confirmed.size} confirmed</span>
        <span class="muted">· {dx.all.qsos.toLocaleString()} QSOs</span>
        {#if onaward && dx.all.worked.size > dx.all.confirmed.size}
          <button class="award" onclick={() => onaward(true)} title="The countries worked but not confirmed yet, with the stations worked in each">Show missing</button>
        {/if}
      </p>
      <p class="muted">{rangeText}</p>
      {#if onaward}
        <p>
          <button class="award" onclick={() => onaward()} title="Every country, by band and mode, against the DXCC awards">Award progress</button>
          <button class="award" onclick={() => (needPlanOpen = true)} title="The bands each country is still missing, and when each band opens to it in your log: when to look">What you need</button>
          {#if ontimelapse}<button class="award" onclick={ontimelapse} title="Replay your whole log on a world map, and save it as a video">▶ Time-lapse</button>{/if}
          {#if onyear}<button class="award" onclick={onyear} title="Your year on the air, as story cards to share">Year in review</button>{/if}
        </p>
      {/if}
      {#if dx.classes.length}
        <table>
          <thead>
            <tr><th></th><th>QSOs</th><th>Worked</th><th>Cfmd</th></tr>
          </thead>
          <tbody>
            {#each dx.classes as [c, t] (c)}
              <tr><td>{CLASS_NAME[c]}</td><td>{t.qsos.toLocaleString()}</td><td>{t.worked.size}</td><td>{t.confirmed.size}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>
  {:else if id === "bands"}
    <section>
      <div class="head"><h3>By band</h3>{#if pop("bands")}<PopOutButton onclick={pop("bands")!} />{/if}</div>
      <table>
        <thead>
          <tr><th></th><th>QSOs</th><th>Worked</th><th>Cfmd</th></tr>
        </thead>
        <tbody>
          {#each dx.bands as [band, t] (band)}
            <tr><td>{band}</td><td>{t.qsos.toLocaleString()}</td><td>{t.worked.size}</td><td>{t.confirmed.size}</td></tr>
          {/each}
        </tbody>
      </table>
      {#if onopenings}
        <p><button class="award" onclick={onopenings} title="Your contacts by band and hour: when each band has been open for you">When bands open</button></p>
      {/if}
    </section>
  {:else if id === "info"}
    <InfoPanel {view} {place} {ownSpots} onpopout={pop("info")} />
  {:else if id === "conditions"}
    <ConditionsPanel locator={view.setup.station.locator} {band} {onband} onpopout={pop("conditions")} />
  {:else if id === "map"}
    <MapPanel
      {spots}
      qsos={view.qsos}
      {general}
      locator={view.setup.station.locator}
      fill={!!only || expanded === "map"}
      call={stationCall}
      {ownSpots}
      {heard}
      {heardStatus}
      {place}
      {onspot}
      onpopout={pop("map")}
      {burst}
    />
  {:else if id === "cluster"}
    <ClusterPanel
      {spots}
      status={clusterStatus}
      qsos={view.qsos}
      {onspot}
      {onlookup}
      {onsettings}
      onlogin={onclusterlogin}
      onspotbox={only ? undefined : onspotbox}
      {alertSpotted}
      myCall={stationCall}
      onpopout={pop("cluster")}
      onmove={only ? undefined : onclustermove}
      fill={strip && (heights.cluster != null || beside)}
      chatOn={!!chat?.enabled}
      assistNote={assistedNote(view)}
      {general}
      locator={view.setup.station.locator}
    />
  {:else if id === "grayline"}
    <GrayLinePanel {view} />
  {:else if id === "contests"}
    <ContestsPanel {contests} onstart={onstartcontest} />
  {:else if id === "dxped"}
    <DxpeditionPanel {spots} qsos={view.qsos} {onspot} onpopout={pop("dxped")} />
  {:else if id === "chase"}
    <ChasePanel {spots} qsos={view.qsos} {onspot} />
  {:else if id === "score"}
    {#if view.contest.generic}
      <section>
        <h3>Contacts</h3>
        <div class="total">{view.score.qsos.toLocaleString()}</div>
        <p class="muted">Not scored here. Cabrillo lists this count as the claimed score.</p>
      </section>
    {:else}
      <section>
        <h3>Score</h3>
        <div class="total">{fmt(view.score.total)}</div>
        <table>
          <thead>
            <tr>
              <th></th>
              <th>QSOs</th>
              <th>Pts</th>
              {#if usesMults}<th>Mults</th>{/if}
              <th>Score</th>
            </tr>
          </thead>
          <tbody>
            {#each groups as g (g.name)}
              <tr>
                <td>{g.name}</td>
                <td>{g.qsos}</td>
                <td>{fmt(g.points)}</td>
                {#if usesMults}<td>{g.mults}</td>{/if}
                <td>{fmt(g.score)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if view.score.qtcs}
          <p class="muted">{view.score.qtcs.toLocaleString()} QTCs</p>
        {/if}
        {#if view.score.dupes || view.score.invalid}
          <p class="muted">{view.score.dupes} dupes, {view.score.invalid} invalid</p>
        {/if}
      </section>
    {/if}
  {:else if id === "pace"}
    <ContestPace {view} />
  {:else if id === "gauges"}
    <ContestGauges {view} />
  {:else if id === "missing"}
    <MissingMults {view} {spots} {band} {onspot} />
  {:else if id === "time"}
    <section>
      <h3>Contest time</h3>
      <ContestTiming startIso={view.setup.start} contest={view.contest} />
      <PeriodCountdown contest={view.contest} startIso={view.setup.start} />
      {#if sessions.length}
        {#each sessions as s, i (i)}
          <p class="muted">
            {i ? hhmm(new Date(s.from).toISOString()) : dateTimeText(new Date(s.from).toISOString())} – {hhmm(
              new Date(s.to).toISOString(),
            )}
            {zoneLabel()}
          </p>
        {/each}
      {:else}
        <p class="muted">{dateTimeText(start.toISOString())} – {untilEnd(start, end)} {zoneLabel()}</p>
      {/if}
    </section>
  {:else if id === "contestBands"}
    {@const most = Math.max(1, ...view.score.by_band.map(([, n]) => n))}
    {@const multsOn = bandMults(view)}
    <section>
      <h3>QSOs by band</h3>
      <div class="byband" class:withmults={multsOn.size > 0}>
        {#if multsOn.size}
          <span></span><span></span><span class="head">QSOs</span><span class="head" title="Multipliers first worked on each band">Mults</span>
        {/if}
        {#each view.score.by_band as [b, n] (b)}
          <span class="b">{b}</span>
          <span class="track"><span class="fill" style:width="{(n / most) * 100}%"></span></span>
          <span class="n mono">{n}</span>
          {#if multsOn.size}<span class="n mono m" title="Multipliers first worked on {b}">{multsOn.get(b) ?? 0}</span>{/if}
        {/each}
      </div>
    </section>
  {:else if id === "onoff"}
    <OnOffPanel {view} />
  {:else if id === "qsovalue"}
    <QsoValuePanel {view} {band} />
  {:else if id === "rotator"}
    <RotatorPanel call={entryCall} locator={check?.known_locator ?? null} {place} onopen={onrotator} />
  {:else if id === "chat" && chat}
    <ChatPanel config={chat} call={stationCall} {oncall} onpopout={pop("chat")} hidden={!only && off.includes("chat")} />
  {:else if id === "previous" && check}
    <section>
      <h3>Worked before</h3>
      <table>
        <tbody>
          {#each general ? check.previous.slice(-20).reverse() : check.previous as p (p.id)}
            <tr class:dim={p.dupe}>
              <td class="mono">{general ? dateText(p.time) : hhmm(p.time)}</td>
              <td>{p.band}</td>
              <td>{p.mode}</td>
              {#if general}
                <td class="mono" class:ok={isConfirmed(p)} title={isConfirmed(p) ? "Confirmed" : ""}>
                  {isConfirmed(p) ? "✓" : ""}
                </td>
              {:else}
                <td class="mono">{[p.rcvd_nr, p.rcvd_exch, p.rcvd_locator].filter(Boolean).join(" ")}</td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window {onkeydown} />

{#if needPlanOpen && !strip}
  <NeedPlanDialog {view} onclose={() => (needPlanOpen = false)} />
{/if}

<aside
  class:collapsed={collapsed && !strip}
  class:strip
  class:alone={!!only}
  class:focus={!!expanded}
  class:moving={!!dragging}
  bind:this={column}
  onpointerdown={strip ? undefined : grab}
  ondblclick={strip ? undefined : headerDblclick}
>
  {#if strip}
    {#each stripColumns as col (col.join(" "))}
      <div class="col" class:wide={col.includes("cluster")} style:flex={widths[col[0]] ? `0 1 ${widths[col[0]]}px` : null}>
        {#each col as id (id)}
          <div class="tile" class:dragged={dragging === id} class:sized={heights[id] != null} style:height={heights[id] != null ? `${within(heights[id], limits[id])}px` : null} data-tile={id}>
            <button
              class="grip"
              aria-label="Move this panel: drag it above or below another, or between columns"
              title="Drag to move: above or below another panel, or between them for a column of its own"
              tabindex="-1"
              onpointerdown={(e) => startStripDrag(e, id)}
            ></button>
            {#if onmiddle}
              <button class="hide" aria-label="Move {TILE_NAMES[id]} to the side panels" title="Move to the side panels" onclick={() => onmiddle(id, false)}>⇥</button>
            {/if}
            {@render tile(id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="heightedge"
              title="Drag to make this panel taller or shorter; double-click for its own height"
              onpointerdown={(e) => dragHeight(e, id)}
              ondblclick={() => onheight?.(id, null)}
            ></div>
          </div>
        {/each}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="widthedge"
          title="Drag to make this column wider or narrower; double-click for its own width"
          onpointerdown={(e) => dragWidth(e, col[0])}
          ondblclick={() => onwidth?.(col[0], null)}
        ></div>
      </div>
    {/each}
    {#if stripDrop}
      {#if stripDrop.at == null}
        <div class="dropx" style:left="{stripDrop.x}px" aria-hidden="true"></div>
      {:else}
        <div class="dropin" style:left="{stripDrop.x}px" style:top="{stripDrop.y}px" style:width="{stripDrop.w}px" aria-hidden="true"></div>
      {/if}
    {/if}
  {:else}
  {#each mounted as id (id)}
    <div
      class="tile"
      class:gone={!tiles.includes(id)}
      class:dragged={dragging === id}
      class:expanded={expanded === id}
      data-tile={id}
    >
      {#if !only && expanded === id}
        <button class="back" onclick={() => (expanded = null)} title="Back to the column (Esc)">⤡ Back</button>
      {:else if !only && !expanded}
        <button
          class="grip"
          aria-label="Move this panel: drag it up or down"
          title="Drag to move; double-click the title to fill the column, and again for a window of its own"
          tabindex="-1"
          onpointerdown={(e) => startDrag(e, id)}
        ></button>
        <button
          class="hide"
          aria-label="Hide {TILE_NAMES[id]}"
          title="Hide this panel (bring it back from the foot of the column)"
          onclick={() => hide(id)}>✕</button
        >
        {#if onmiddle && MIDDLE_OK.includes(id)}
          <button class="hide tomiddle" aria-label="Move {TILE_NAMES[id]} to the middle, under the log" title="Move to the middle, under the log" onclick={() => onmiddle(id, true)}>⇤</button>
        {/if}
      {/if}
      {@render tile(id)}
    </div>
  {/each}
  {/if}
  {#if dragging && !strip}<div class="drop" style:top="{dropY}px" aria-hidden="true"></div>{/if}
  {#if restorable.length && !expanded}
    <div class="hidden-tiles">
      <span class="muted">Hidden:</span>
      {#each restorable as id (id)}
        <button onclick={() => restore(id)} title="Show {TILE_NAMES[id]} again">＋ {TILE_NAMES[id]}</button>
      {/each}
    </div>
  {/if}


</aside>

<style>
  /* QSOs by band in a contest: a bar for each, against the busiest. */
  .byband {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 2px 6px;
    align-items: center;
    font-size: 0.78rem;
  }
  .byband .track {
    height: 8px;
    background: var(--readout-bg);
    border-radius: 4px;
    overflow: hidden;
  }
  .byband .fill {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .byband .n {
    text-align: right;
  }
  .byband.withmults {
    grid-template-columns: auto 1fr auto auto;
  }
  .byband .m {
    min-width: 2.2em;
    color: var(--accent);
  }
  .byband .head {
    text-align: right;
    font-size: 0.6rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  aside.collapsed {
    display: none;
  }
  /* Under the log: the tiles side by side, wrapping when there isn't room. */
  /* One line of columns, never wrapping (a column wrapped below would sit far from the rest, out of sight): they
     share the width, narrower as need be, down to a width each still reads at, and scroll sideways past that. */
  aside.strip {
    flex-direction: row;
    flex-wrap: nowrap;
    align-items: flex-start;
    overflow-x: auto;
    overflow-y: hidden;
  }
  /* Columns of tiles, each as tall as what it shows (scrolling within the row when the row is given less), and a
     compact width, but for the DX cluster's, which takes the width that's left. A width dragged replaces these. */
  aside.strip > .col {
    position: relative;
    flex: 0 1 300px;
    min-width: 0;
    max-height: 100%;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  /* The column scrolls, so its grips and edge sit inside it, where they'd otherwise be cut off. */
  aside.strip > .col {
    padding: 4px 8px 0 0;
    box-sizing: border-box;
  }
  aside.strip .col .grip {
    top: -3px;
  }
  aside.strip .col > .widthedge {
    right: 0;
  }
  aside.strip > .col {
    padding-bottom: 8px;
  }
  /* A height dragged: the panel fills it, scrolling within. */
  aside.strip .col > .tile.sized > :global(section) {
    height: 100%;
    box-sizing: border-box;
    overflow: auto;
  }
  .heightedge {
    position: absolute;
    left: 30px;
    right: 30px;
    bottom: -7px;
    height: 8px;
    cursor: ns-resize;
    z-index: 3;
    border-radius: 4px;
  }
  .heightedge:hover {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  aside.strip > .col.wide {
    flex: 1 1 420px;
    min-width: 300px;
  }
  aside.strip > .col:not(.wide) {
    min-width: 200px;
  }
  aside.strip .col > .tile {
    position: relative;
    flex-shrink: 0;
  }
  .dropin {
    position: absolute;
    height: 3px;
    margin-top: -1px;
    border-radius: 2px;
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent);
    pointer-events: none;
  }
  /* In a row given its height: each tile scrolls within it. */
  aside.strip {
    height: 100%;
    box-sizing: border-box;
    position: relative;
  }
  .widthedge {
    position: absolute;
    top: 10px;
    bottom: 10px;
    right: -6px;
    width: 8px;
    cursor: ew-resize;
    z-index: 3;
    border-radius: 4px;
  }
  .widthedge:hover {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .dropx {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 3px;
    margin-left: -1px;
    border-radius: 2px;
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent);
    pointer-events: none;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow: auto;
  }
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
  }
  /* Docked, panels keep their size and the column scrolls, rather than
     squashing the lists to nothing in a short window. */
  aside:not(.alone) > :global(section),
  aside:not(.alone) > .tile {
    flex-shrink: 0;
  }
  aside.alone {
    height: 100vh;
    padding: 10px;
  }
  aside.alone > .tile {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  aside.alone > .tile > :global(section) {
    flex: 1;
    min-height: 0;
  }
  .tile {
    position: relative;
  }
  .tile.gone {
    display: none;
  }
  /* One tile filling the column: the rest are out of sight, not gone. */
  aside.focus > .tile:not(.expanded) {
    display: none;
  }
  aside.focus > .tile.expanded {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  aside.focus > .tile.expanded > :global(section) {
    flex: 1;
    min-height: 0;
  }
  aside.focus :global(ul) {
    max-height: none;
  }
  .back {
    all: unset;
    position: absolute;
    top: -2px;
    right: 10px;
    z-index: 2;
    box-sizing: border-box;
    height: 16px;
    padding: 0 8px;
    line-height: 14px;
    font-size: 0.65rem;
    color: var(--accent);
    border-radius: 5px;
    background: var(--panel);
    border: 1px solid var(--accent);
    cursor: pointer;
  }
  /* A handle on each tile's top edge, shown on hover, as on the main column's panels. */
  .grip {
    all: unset;
    position: absolute;
    /* On the top border, inside the column, which would cut off anything above it. */
    top: -2px;
    left: 50%;
    z-index: 2;
    width: 44px;
    height: 9px;
    margin-left: -22px;
    border-radius: 5px;
    background:
      radial-gradient(circle, var(--muted) 1px, transparent 1.5px) 0 0 / 6px 4px,
      var(--panel);
    border: 1px solid var(--border);
    cursor: grab;
    opacity: 0;
    transition: opacity 0.15s;
  }
  .tile:hover > .grip,
  .tile:hover > .hide,
  .hide:focus-visible,
  aside.moving .grip {
    opacity: 1;
  }
  /* The same on the top border, at the right: hides the tile. */
  .hide.tomiddle {
    right: 34px;
  }
  .hide {
    all: unset;
    position: absolute;
    top: -2px;
    right: 10px;
    z-index: 2;
    box-sizing: border-box;
    width: 22px;
    height: 14px;
    line-height: 12px;
    text-align: center;
    font-size: 0.6rem;
    color: var(--muted);
    border-radius: 5px;
    background: var(--panel);
    border: 1px solid var(--border);
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.15s;
  }
  .hide:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  .hidden-tiles {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 0.8rem;
  }
  .hidden-tiles button {
    font-size: 0.75rem;
    padding: 2px 8px;
  }
  .grip:hover {
    border-color: var(--accent);
  }
  aside {
    position: relative;
  }
  /* Tiles are moved by dragging their titles. */
  aside:not(.alone) .tile :global(h3) {
    cursor: grab;
  }
  aside.moving,
  aside.moving :global(*) {
    cursor: grabbing !important;
    user-select: none;
  }
  .tile.dragged {
    opacity: 0.45;
  }
  .drop {
    position: absolute;
    left: 0;
    right: 0;
    height: 3px;
    margin-top: -1px;
    border-radius: 2px;
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent);
    pointer-events: none;
  }
  aside.alone :global(ul) {
    max-height: none;
  }
  .award {
    font-size: 0.75rem;
    padding: 2px 10px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 0 6px;
  }
  .head h3 {
    margin: 0;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  p {
    margin: 2px 0;
  }
  /* The headline number, on a small LCD readout. */
  .total {
    font-family: ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace;
    font-variant-numeric: tabular-nums;
    font-size: 2.3rem;
    font-weight: 700;
    line-height: 1.2;
    color: var(--readout-fg);
    text-shadow: var(--glow);
    text-align: center;
    background: var(--readout-bg);
    border: 1px solid var(--readout-border);
    border-radius: var(--radius);
    box-shadow: var(--readout-inset);
    padding: 2px 10px;
    margin-bottom: 6px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.88rem;
  }
  th {
    text-align: right;
    font-weight: 500;
    color: var(--muted);
    font-size: 0.75rem;
  }
  td {
    padding: 2px 0;
  }
  td + td {
    text-align: right;
  }
  .muted {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .dim {
    opacity: 0.55;
  }
  .ok {
    color: var(--ok);
  }
</style>
