<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import {
    api,
    applyChange,
    emptyStation,
    errorText,
    modeClass,
    formatFreq,
    pad,
    dayBound,
    rangeTest,
    RIG_STATUS_EVENT,
    OPEN_FILE_EVENT,
    CONFIRM_CLOSE_EVENT,
    GO_TO_BAND_EVENT,
    LOG_CHANGED_EVENT,
    TYPED_PLACE_EVENT,
    SHARED_CHANGE_EVENT,
    SHARED_ONLINE_EVENT,
    fillChanged,
    LOOKUP_SPOT_EVENT,
    OPEN_SETTINGS_EVENT,
    USE_SPOT_EVENT,
    CLUBLOG_ERROR_EVENT,
    CLUBLOG_SENT_EVENT,
    QRZ_SENT_EVENT,
    LOTW_SENT_EVENT,
    EQSL_SENT_EVENT,
    UPLOAD_PROGRESS_EVENT,
    CONFIRM_PROGRESS_EVENT,
    type FetchStep,
    type MergeSummary,
    CLUSTER_SPOT_EVENT,
    CLUSTER_STATUS_EVENT,
    HEARD_REPORTS_EVENT,
    HEARD_STATUS_EVENT,
    WSJTX_QSO_EVENT,
    WSJTX_DECODE_EVENT,
    type WsjtxDecode,
    WSJTX_DX_CALL_EVENT,
    type WsjtxDxCall,
    ADIF_BACKUP_ERROR_EVENT,
    WSJTX_STATUS_EVENT,
    type WsjtxQso,
    type WsjtxStatus,
    type HeardReport,
    type HeardStatus,
    type Changed,
    type CheckResult,
    type ContestDef,
    type DateRange,
    type LogSetup,
    type LogView,
    type PlaceEdit,
    type Qso,
    type QsoInput,
    qsoOf,
    type KeyerConfig,
    type QrzConfig,
    type QsoRow,
    type RigStatus,
    type Settings,
    type ClusterConfig,
    type ClubLogConfig,
    type DatabaseState,
    type ClusterStatus,
    type Spot,
    type CabrilloFinding,
    type DeviceStatus,
    type HandoffPreview,
    type PairRequest,
    type HandoffReceived,
    PAIR_REQUEST_EVENT,
    PAIR_CLOSED_EVENT,
    HANDOFF_RECEIVED_EVENT,
    HANDOFF_LISTS_EVENT,
    fillView,
  } from "$lib/api";
  import { POTA_UPLOAD_ALLOWED } from "$lib/pota";
  import { onBack } from "$lib/backstack";
  import RoleBanner from "$lib/components/RoleBanner.svelte";
  import EntryLine from "$lib/components/EntryLine.svelte";
  import BandSpectrum from "$lib/components/BandSpectrum.svelte";
  import { PLANS } from "$lib/bandplan";
  import LogTable from "$lib/components/LogTable.svelte";
  import ClusterPanel from "$lib/components/ClusterPanel.svelte";
  import ScorePanel, { PANEL_TITLES, TILE_ORDER_KEY, type PanelId } from "$lib/components/ScorePanel.svelte";
  import { bandOfKhz } from "$lib/bands";
  import { parkProgram, parkRefs } from "$lib/exchange";
  import { cancelStorms, checkLightning, checkStorms, storm, stormPrefs, STORM_EVERY_MS, type StormAlert } from "$lib/stormwatch.svelte";
  import { LIGHTNING_ALLOWED, LIGHTNING_EVERY_MS } from "$lib/lightning";
  import ProtectIcon from "$lib/components/ProtectIcon.svelte";
  import { guard, isClose, isStorm, protectAt, protectIfClose, protectOf, protects, protectStation, restoreStation, standDown } from "$lib/protect.svelte";
  import { locate } from "$lib/location";
  import { parkData } from "$lib/parks.svelte";
  import { hiddenKey, setViewMode, viewForLog, viewMode, VIEW_MODES } from "$lib/viewmode.svelte";
  import { AUTO_FETCH_EVERY_MS, AUTO_FETCH_GAP_MS, autoFetch, lastFetched, noteFetched } from "$lib/autofetch.svelte";
  import { applyMinimal, enterMinimal, leaveMinimal, rememberMinimalSize } from "$lib/minimalwindow";
  import { currentMonitor, getCurrentWindow, LogicalSize, UserAttentionType } from "@tauri-apps/api/window";
  import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
  import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { emit } from "@tauri-apps/api/event";
  import SelfSpotForm from "$lib/components/SelfSpotForm.svelte";
  import SetupDialog, { type Lookups } from "$lib/components/SetupDialog.svelte";
  import ContestReportDialog from "$lib/components/ContestReportDialog.svelte";
  import ScoreReplayDialog from "$lib/components/ScoreReplayDialog.svelte";
  import type { DeviceTab, SettingsSection } from "$lib/components/LookupSettings.svelte";
  import NewOneBanner, { MILESTONES, type Celebration } from "$lib/components/NewOneBanner.svelte";
  import { logIndex } from "$lib/logindex";
  import { loadWorked, needIndex } from "$lib/needed.svelte";
  import { loadVerdictData, stationVerdict, type OnAir } from "$lib/verdict.svelte";
  import { URGENT, type Heading } from "$lib/verdict";
  import { loadChase, refreshChaseCalls } from "$lib/chase.svelte";
  import { chirp } from "$lib/chirp.svelte";
  import { spotMode } from "$lib/bandplan";
  import RigDialog from "$lib/components/RigDialog.svelte";
  import RotatorDialog from "$lib/components/RotatorDialog.svelte";
  import AntennaDialog from "$lib/components/AntennaDialog.svelte";
  import KeyerDialog from "$lib/components/KeyerDialog.svelte";
  import { rotator, stopRotator, togglePath, turnToCall, watchRotator } from "$lib/rotator.svelte";
  import { setHue, setTheme, theme } from "$lib/theme.svelte";
  import Brand from "$lib/components/Brand.svelte";
  import WindowControls from "$lib/components/WindowControls.svelte";
  import Clock from "$lib/components/Clock.svelte";
  import LogChooser from "$lib/components/LogChooser.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import { handlers as remoteHandlers, leave as leaveRemote, remote } from "$lib/remote.svelte";
  import { isMyCall, assistedNote, locatorToLatLon } from "$lib/contestinfo";
  import { spotAllowed } from "$lib/spotfilter";
  import { rowMax, rowMin, watch, within } from "$lib/tilemin";
  import { bandLock, multiSingle } from "$lib/bandrule";
  import { checkForUpdate, checkPhoneUpdate, restartNow, reviewUpdate, updates } from "$lib/updates.svelte";
  import { fieldView, isMobile } from "$lib/platform";
  import { readable, saveOnPhone } from "$lib/phonefiles";
  import FieldView from "$lib/components/FieldView.svelte";
  import QuickStart from "$lib/components/QuickStart.svelte";
  import FieldHome from "$lib/components/FieldHome.svelte";

  /** The operator's database and the logs in it: the start screen and the chooser show these. */
  let database = $state<DatabaseState | null>(null);
  /** The log chooser, over a log that's open. */
  let chooserDialog = $state(false);
  /** A single-log file handed to the app (double-clicked) while no database was open. */
  let pendingImport = $state<string | null>(null);
  const DB_FILTER = [{ name: "QSOXchange database", extensions: ["qsodb"] }];
  const LOG_FILE_FILTER = [
    { name: "Log file: QSOXchange, OpenVKCL, or ADIF or database (.s3db) from N1MM+", extensions: ["qsox", "ovkcl", "adi", "adif", "s3db"] },
  ];
  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const folderName = (p: string) => p.split(/[\\/]/).slice(0, -1).pop() ?? "its folder";

  let contests = $state<ContestDef[]>([]);
  let contestErrors = $state<string[]>([]);
  let settings = $state<Settings | null>(null);
  // Raw: the log is only ever replaced, never changed in place, so Svelte
  // needn't track each of what can be tens of thousands of rows.
  let view = $state.raw<LogView | null>(null);
  let logVersion = $state(0);
  let rig = $state<RigStatus>({ connected: false, freq_hz: null, band: null, mode: null, rig_mode: null, error: null });
  let clusterStatus = $state<ClusterStatus>({ connected: false, node: "", error: null, clash: null });
  /** Stations that heard you, from the Reverse Beacon Network and PSK Reporter, for the map. */
  let heard = $state<HeardReport[]>([]);
  let heardStatus = $state<HeardStatus | null>(null);
  /** Recent DX cluster spots, oldest first: the last two hours, as the backend keeps. */
  let spots = $state<Spot[]>([]);
  const KEEP_SPOTS = 8000;
  const KEEP_SPOTS_MS = 6 * 3_600_000;
  let version = $state("");
  let notice = $state("");
  let noticeIsError = $state(false);
  let check = $state<CheckResult | null>(null);
  let typedCall = $state("");
  // ---- Closing with a contact typed but not logged: asked about first, as N1MM+ does. ----
  /** The call being asked about, while the question is up. */
  let closeAsk = $state<string | null>(null);
  $effect(() => {
    // Only with a log open: the entry line keeps its last call when the log is closed.
    api.setUnlogged((view && typedCall.trim()) || null).catch(() => {});
  });

  /** Setup: the log's (or a new log's) setup, or none for the Lookups tab alone. */
  let setupDialog = $state<{ log: { initial: LogSetup; isNew: boolean } | null; tab?: "log" | SettingsSection } | null>(null);
  let moveDialog = $state(false);
  let rigDialog = $state(false);
  let aboutDialog = $state(false);
  /** The first-launch setup guide (or run again from About). */
  let welcomeWizard = $state(false);
  let editRow = $state<QsoRow | null>(null);
  let cabrillo = $state<string | null>(null);
  /** What the Cabrillo check found in the log being exported. */
  let cabrilloFindings = $state<CabrilloFinding[]>([]);
  let adifDialog = $state<{ kind: "import" | "export"; file?: string } | null>(null);
  /** Dates the log is shown between, in general logs. */
  let range = $state<DateRange>({ from: "", to: "" });

  let entry: EntryLine | undefined = $state();
  /** The band spectrum, when it's on show (the Advanced view): Ctrl+↑ and Ctrl+↓ go to its next needed station. */
  let spectrum: BandSpectrum | undefined = $state();
  /** The title bar's drop-downs: which is open, and where it hangs (under its button). */
  let menuOpen = $state<"log" | "view" | "more" | null>(null);
  // A phone's Back closes the menu (not the app).
  $effect(() => {
    if (menuOpen) return onBack(() => (menuOpen = null));
  });
  let menuAt = $state({ x: 0, y: 0 });

  // ---- The title bar in a narrow window: what doesn't fit goes into More ▾, rather than under the readouts. ----
  /** The menu's buttons that can be tucked away, the first to go first. Log always stays. The DXpedition ticker
   * is only hidden (it isn't in More): it's what's left of the spots, which the DX cluster panel has. */
  const TUCK_ORDER = ["about", "mission", "awards", "ticker", "views", "settings"] as const;
  type Tuck = (typeof TUCK_ORDER)[number];
  let navEl = $state<HTMLElement>();
  let tucked = $state<Tuck[]>([]);
  /** Below this width the accent colour slider leaves the title bar for More ▾ too. */
  const NARROW = 1400;
  let narrowTitle = $state(false);
  /** Show everything, then tuck buttons away in TUCK_ORDER until the menu fits. Done on the elements
   * directly, in one go, so nothing is drawn in between. */
  function fitNav() {
    const nav = navEl;
    if (!nav) return;
    const items = new Map<Tuck, HTMLElement>();
    for (const el of nav.querySelectorAll<HTMLElement>("[data-tuck]")) {
      el.style.display = "";
      items.set(el.dataset.tuck as Tuck, el);
    }
    const more = nav.querySelector<HTMLElement>(".more");
    if (more) more.style.display = "";
    const away: Tuck[] = [];
    const fits = () => nav.scrollWidth <= nav.clientWidth;
    for (const t of TUCK_ORDER) {
      if (fits()) break;
      const el = items.get(t);
      if (!el) continue;
      el.style.display = "none";
      away.push(t);
    }
    // Something wide that went late (the ticker) can leave room for what went before it: bring those back while they fit.
    for (const t of [...away].reverse()) {
      const el = items.get(t)!;
      el.style.display = "";
      if (fits()) away.splice(away.indexOf(t), 1);
      else el.style.display = "none";
    }
    // More stays for the accent colour in a narrow window, even when every button fits.
    if (more && !away.some((t) => t !== "ticker") && !narrowTitle) more.style.display = "none";
    if (away.join() !== tucked.join()) tucked = away;
  }
  $effect(() => {
    const nav = navEl;
    if (!nav) return;
    const watch = new ResizeObserver(() => fitNav());
    watch.observe(nav);
    const media = matchMedia(`(max-width: ${NARROW}px)`);
    const narrowed = () => {
      narrowTitle = media.matches;
      fitNav();
    };
    narrowed();
    media.addEventListener("change", narrowed);
    return () => {
      watch.disconnect();
      media.removeEventListener("change", narrowed);
    };
  });
  // What's in the menu can change its width without the window changing: fit it again.
  $effect(() => {
    void [joined, remote.hostCall, sharedOperators.length, updates.available, updates.installing, !!view, notice, showNotice, dxTick?.spot.call];
    tick().then(fitNav);
  });

  function toggleMenu(which: "log" | "view" | "more", e: MouseEvent) {
    if (menuOpen === which) {
      menuOpen = null;
      return;
    }
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menuAt = { x: Math.min(r.left, innerWidth - 240), y: r.bottom + 4 };
    menuOpen = which;
  }
  const openSetup = () => (setupDialog = { log: view ? { initial: view.setup, isNew: false } : null });
  /** A menu item: close the menu, then do it. */
  function menuDo(f: () => unknown) {
    menuOpen = null;
    f();
  }

  /** The DXCC award's progress, opened from the DXCC tile. */
  let awardOpen = $state(false);
  /** The DXCC award opened at the countries worked but not confirmed. */
  let awardMissing = $state(false);
  /** Every award (DXCC, WAZ, WAC, WPX, VUCC) against the log, from the title bar. */
  let awardsOpen = $state(false);
  /** The log replayed on a world map, from the DXCC tile. */
  let timelapseOpen = $state(false);
  /** The year in review, from the DXCC tile. */
  let yearOpen = $state(false);
  /** The chart of when the bands open, from the By band tile. */
  let openingsOpen = $state(false);

  let worked = $derived(view ? logIndex(view.qsos).calls : new Set<string>());
  let general = $derived(!!view?.contest.general);
  let rangeRows = $derived.by(() => {
    if (!view || !general) return [];
    const inRange = rangeTest(range);
    return view.qsos.filter((q) => inRange(q.time));
  });

  /** Post a contact's station to the DX cluster: its call, at the frequency it was worked on, with its mode as the comment. */
  /** Spot a contact from the log: the spot box, with its call, frequency and mode, for a comment before it goes. */
  function spotFromLog(row: QsoRow) {
    spotBox = {
      call: row.call,
      freq: row.freq_khz ?? null,
      comment: row.mode,
      quick: true,
      worked: row.time,
      mode: row.mode,
      // A hunter's or chaser's contact: the park or summit the station was at, ready to spot as an activation.
      reference: row.summit || (row.park ?? "").split(",")[0]?.trim() || "",
    };
  }

  const UPDATE_EVERY_MS = 6 * 60 * 60 * 1000;
  /** Look for a new version quietly; one not seen before (and not skipped) is offered: its notes open, with
   * Install, Not now and Skip this version. Not in the middle of a contest: there it's only mentioned, beside the
   * Update button. */
  async function lookForUpdate() {
    // A phone: no updater, so it's said, and About has the APK.
    if (isMobile) {
      const before = updates.phone?.version;
      const found = await checkPhoneUpdate(true);
      if (found && found !== before) say(`QSOXchange ${found} is out: ☰ › About has the APK`);
      return;
    }
    const before = updates.available?.version;
    const found = await checkForUpdate(true);
    if (!found || found.version === before) return;
    if (view && !view.contest.general) say(`QSOXchange ${found.version} is out: Update shows what's new`);
    else reviewUpdate();
  }

  function say(text: string, isError = false) {
    notice = text;
    noticeIsError = isError;
    noticeAt = now = Date.now();
  }

  /** The station being looked up, from a right-click on a spot. */
  let lookupSpot = $state<Spot | null>(null);
  /** The box to spot a station by typing it: started from the call on the entry line and the radio's frequency. */
  let spotBox = $state<{
    call: string;
    freq: number | null;
    comment?: string;
    quick?: boolean;
    worked?: string;
    mode?: string;
    reference?: string;
  } | null>(null);
  function openSpotBox() {
    spotBox = { call: typedCall.trim().toUpperCase(), freq: rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null };
  }
  /** The QTC window (WAE) is open. */
  let qtcDialog = $state(false);
  /** The end-of-contest report. */
  let reportDialog = $state(false);
  /** Debug mults: each contact's multipliers. */
  let multTrace = $state(false);
  /** Score replay. */
  let replayDialog = $state(false);
  /** The windows for sharing this computer's log, and for joining another's. */
  let shareDialog = $state(false);
  /** Paired field loggers and this computer's own pairing, for the Log menu's hand-off items. */
  let devices = $state<DeviceStatus | null>(null);
  /** A hand-off file checked and waiting to be taken. */
  let handoff = $state<{ path: string; preview: HandoffPreview } | null>(null);
  /** On the main logger: field loggers asking to pair, each with the code its screen shows. */
  let pairAsks = $state<PairRequest[]>([]);
  /** On the main logger: what a field logger just sent, to say so and offer its log. */
  let received = $state<HandoffReceived | null>(null);
  /** On a field logger: sending failed, so check the connection step by step. */
  let sendFailed = $state("");
  /** On a field logger: what the main logger did with a send, to say so plainly. */
  let sent = $state<{ added: number; repeats: number; log_name: string } | null>(null);
  let joinDialog = $state(false);
  /** Who has joined the log this computer is sharing. */
  let sharedOperators = $state<string[]>([]);
  /** This computer is working on another's log: it keeps the log, and this is a place to log into it. */
  /** Joined to another computer's log, including while it rejoins. */
  let joined = $derived(remote.status === "connected" || remote.status === "reconnecting");
  /** Shown on the Log button while this log is shared, or another's joined: what the Share button said. */
  let shareState = $derived(joined ? `shared with ${remote.hostCall}` : sharedOperators.length ? `sharing (${sharedOperators.length})` : "");

  /** Spots of your own call, oldest first: marked in the cluster list, and in the info tile. */
  let ownSpots = $state<Spot[]>([]);

  function myCall(): string {
    return view?.setup.station.callsign || settings?.station.callsign || "";
  }

  function noteOwnSpot(s: Spot) {
    if (!isMyCall(s.call, myCall())) return;
    ownSpots = [...ownSpots.slice(-49), s];
    alertOwnSpot(s);
  }

  // ---- Minimal: a small window, and still told when you're spotted (there's no DX cluster panel to show it). ----
  /** Your call, just spotted, shown in the corner for a while. */
  let spottedAlert = $state<Spot | null>(null);
  /** The alert is Settings' test: clicking it just closes it, rather than tuning to a made-up spot. */
  let spottedTest = $state(false);
  let spottedTimer: ReturnType<typeof setTimeout> | undefined;
  const SPOTTED_MS = 30_000;
  function alertOwnSpot(s: Spot) {
    if (viewMode.mode !== "minimal" || !(settings?.cluster.alert_spotted ?? true)) return;
    showSpotted(s, false);
  }
  /** The alert, and when QSOXchange isn't in front (or it's a test), a notification. */
  async function showSpotted(s: Spot, test: boolean) {
    spottedAlert = s;
    spottedTest = test;
    clearTimeout(spottedTimer);
    spottedTimer = setTimeout(() => (spottedAlert = null), SPOTTED_MS);
    if (!outOfSight() && !test) return;
    // Not in front: the dock or taskbar, and a notification.
    getCurrentWindow().requestUserAttention(UserAttentionType.Informational).catch(() => {});
    try {
      if (await mayNotify()) {
        sendNotification({
          title: `${test ? "Test: " : ""}${s.call} spotted on ${s.freq_khz.toFixed(1)} kHz`,
          body: `By ${s.spotter} at ${hhmmUtc(s.time)}${s.comment ? ` · ${s.comment}` : ""}`,
        });
      }
    } catch {
      // No notifications here: the alert in the window still shows.
    }
  }

  // ── Needed stations: an alert when one is spotted or decoded ────────────────
  type Wanted = {
    call: string;
    band: string;
    title: "NEEDED" | "CHASED";
    detail: string;
    heading: Heading | null;
    spot: Spot | null;
    /** Worth breaking off for: a new country, or one on the chase list. */
    urgent: boolean;
    at: number;
  };
  let neededAlert = $state<Wanted | null>(null);
  let neededTimer: ReturnType<typeof setTimeout> | undefined;
  /** When each call and band was last alerted, so a busy one isn't repeated. */
  const neededAt = new Map<string, number>();
  const NEEDED_REALERT_MS = 30 * 60_000;
  /** Spots older than this (the node's backlog on connecting) aren't alerted to. */
  const NEEDED_FRESH_MS = 10 * 60_000;

  // The other logs, for what's been worked: read again when another log is opened.
  let workedFor = $derived(view ? `${view.path}|${view.name}` : "");
  $effect(() => {
    if (workedFor) {
      loadWorked();
      loadChase();
    }
  });
  // A contact logged may tick off a chased call.
  $effect(() => {
    if (view?.qsos) refreshChaseCalls();
  });

  loadVerdictData();

  /** What you're doing that an alert would interrupt: transmitting (a chirp would go out on the air), or working a
   * station (a call on the entry line). */
  let busy = $derived(rig.transmitting === true ? "tx" : typedCall.trim() ? "typing" : null);
  /** The alert kept back while busy: the most urgent, else the latest. */
  let held: Wanted | null = null;
  /** A kept-back alert older than this has gone stale. */
  const HELD_MS = 5 * 60_000;
  $effect(() => {
    if (busy || !held) return;
    const h = held;
    held = null;
    if (Date.now() - h.at < HELD_MS) showNeeded(h);
  });

  function alertNeeded(s: OnAir, detail: string, spot: Spot | null) {
    const levels = settings?.cluster.alert_needed ?? ["country"];
    // In a non-assisted entry an alert would be assistance.
    if (!view || assistedNote(view) || isMyCall(s.call, myCall())) return;
    const general = view.contest.general;
    const v = stationVerdict(s, view.qsos, { general, myCall: myCall(), locator: view.setup.station.locator });
    // The chase list always; the rest as ticked under Settings › DX cluster, but not in a park or summit activation,
    // where you're running stations, not hunting countries.
    const activating = view.contest.number_rules === "pota" || view.contest.number_rules === "sota";
    const wanted = v.reasons.filter((r) => r.kind === "chase" || (!activating && levels.includes(r.kind)));
    if (!wanted.length) return;
    const urgent = wanted[0].weight >= URGENT;
    // In a contest, only what's worth breaking off for.
    if (!general && !urgent) return;
    const band = s.band ?? "";
    const k = `${s.call}|${band}`;
    if (Date.now() - (neededAt.get(k) ?? 0) < NEEDED_REALERT_MS) return;
    neededAt.set(k, Date.now());
    const beam = v.heading ? ` · beam ${Math.round(v.heading.short)}°` : "";
    const w: Wanted = {
      call: s.call,
      band,
      title: wanted[0].kind === "chase" ? "CHASED" : "NEEDED",
      detail: `${wanted.slice(0, 3).map((r) => r.text).join(" · ")} · ${detail}${beam}`,
      heading: v.heading,
      spot,
      urgent,
      at: Date.now(),
    };
    // Transmitting: everything waits. Working a station: all but the urgent wait.
    if (busy === "tx" || (busy === "typing" && !urgent)) {
      if (!held || urgent || !held.urgent) held = w;
      return;
    }
    showNeeded(w);
  }

  function showNeeded(w: Wanted) {
    neededAlert = w;
    chirp("needed");
    clearTimeout(neededTimer);
    neededTimer = setTimeout(() => (neededAlert = null), SPOTTED_MS);
    if (outOfSight()) notifyNeeded(`${w.title === "CHASED" ? "Chased" : "Needed"}: ${w.call} on ${w.band}`, w.detail);
  }

  /** QSOXchange isn't where you can see it, so an alert goes out as a notification too. On a phone, whether it's out
   * of sight: its WebView rarely has the focus a computer's window does, so "not focused" was nearly always, and an
   * alert asked for notifications in the middle of an activation. */
  function outOfSight(): boolean {
    return isMobile ? document.hidden : !document.hasFocus();
  }

  /** Whether a notification may be sent. A computer asks the first time; a phone never asks in the middle of an alert
   * (Settings › DX cluster has Allow notifications, to be asked when you choose). */
  async function mayNotify(): Promise<boolean> {
    if (await isPermissionGranted()) return true;
    return !isMobile && (await requestPermission()) === "granted";
  }

  // ---- The storm watch: a thunderstorm or strong gust coming at your position, said before it arrives. ----
  /** The warning showing, until dismissed. */
  let stormShown = $state<StormAlert | null>(null);
  /** Where to look: on a phone, where it is (or the park's position); on a computer, the station's grid square. */
  async function stormPosition(): Promise<{ lat: number; lon: number; where: string } | null> {
    if (isMobile) {
      const refs = view && view.contest.number_rules === "pota" ? parkRefs(view.setup.sent_number) : [];
      const p = await locate(refs).catch(() => null);
      if (!p) return null;
      return { lat: p.latitude, lon: p.longitude, where: p.source === "park" && refs[0] ? refs[0] : "your position" };
    }
    const at = locatorToLatLon(view?.setup.station.locator || settings?.station.locator || "");
    return at ? { lat: at.lat, lon: at.lon, where: "your QTH" } : null;
  }
  async function watchStorms() {
    if (!stormPrefs.on) return;
    const pos = await stormPosition();
    if (!pos) {
      storm.error = isMobile ? "Where are you? Allow the location for the storm watch" : "Set your grid square (Settings › Log setup) for the storm watch";
      return;
    }
    const fresh = await checkStorms(pos.lat, pos.lon, pos.where);
    void protectAuto();
    if (!fresh.length) return;
    // A storm before a gust: it's the one that matters.
    stormShown = fresh.find((a) => a.kind === "storm") ?? fresh[0];
    getCurrentWindow().requestUserAttention(UserAttentionType.Critical).catch(() => {});
    try {
      if (await mayNotify()) for (const a of fresh) sendNotification({ title: a.kind === "storm" ? "Storm watch" : "Wind watch", body: a.text });
    } catch {
      // No notifications here: the banner still shows.
    }
  }
  /** Lightning detected near you (once Blitzortung agrees: LIGHTNING_ALLOWED): a warning when it's first seen, and
   * again as it comes nearer. */
  async function watchLightning() {
    if (!LIGHTNING_ALLOWED || !stormPrefs.on || !stormPrefs.lightning) return;
    const pos = await stormPosition();
    if (!pos) return;
    const alert = await checkLightning(pos.lat, pos.lon);
    void protectAuto();
    if (!alert) return;
    stormShown = alert;
    getCurrentWindow().requestUserAttention(UserAttentionType.Critical).catch(() => {});
    try {
      if (await mayNotify()) sendNotification({ title: "Lightning near you", body: alert.text });
    } catch {
      // No notifications here: the banner still shows.
    }
  }
  /** Protecting the station (a computer's: Settings › Weather alerts), as saved. */
  let protectCfg = $derived(protectOf(settings?.protect));
  /** The warning showing is one the station can be protected for (a storm or lightning, on a computer, with
   * something set up). */
  let stormGuarding = $derived(!isMobile && !!stormShown && isStorm(stormShown) && protects(protectCfg));
  /** The storm warning cancelled: closed, not said again for this storm, and nothing more done by itself for it. */
  function cancelStorm() {
    cancelStorms();
    standDown();
    clearTimeout(protectTimer);
    protectDue = null;
    stormShown = null;
  }
  /** When what's set to be done by itself will be, for a storm not yet close enough (for the warning to say). */
  let protectDue = $state<number | null>(null);
  let protectTimer: ReturnType<typeof setTimeout> | undefined;
  /** When the storm is close, whatever's set to be done by itself: done, and said on the warning and in a
   * notification. Not close yet, it's done at the moment it will be: the forecast is looked at only every 15
   * minutes, which could be too late. */
  async function protectAuto() {
    if (isMobile) return;
    clearTimeout(protectTimer);
    protectDue = null;
    const said = await protectIfClose(protectCfg, storm.alerts);
    if (said) {
      stormShown ??= storm.alerts.find((a) => isClose(a, protectCfg.within_minutes)) ?? null;
      try {
        if (await mayNotify()) sendNotification({ title: guard.bad ? "Station not fully protected" : "Station protected", body: said });
      } catch {
        // No notifications here: the banner says it.
      }
      return;
    }
    protectDue = protectAt(protectCfg, storm.alerts);
    if (protectDue != null) protectTimer = setTimeout(() => void protectAuto(), Math.max(1000, protectDue - Date.now() + 500));
  }
  // Settings saved (the minutes, or Do it by itself): the moment worked out again.
  $effect(() => {
    void protectCfg;
    // Only the settings: what protectAuto reads (what's been done) mustn't run it again, or putting things back
    // would be undone at once.
    if (started) untrack(() => void protectAuto());
  });
  // Looked at again at once when its settings change.
  $effect(() => {
    void [stormPrefs.on, stormPrefs.storms, stormPrefs.gusts, stormPrefs.gustKmh, stormPrefs.hours];
    if (!started) return;
    const t = setTimeout(() => void watchStorms(), 1500);
    return () => clearTimeout(t);
  });

  async function notifyNeeded(title: string, body: string) {
    getCurrentWindow().requestUserAttention(UserAttentionType.Informational).catch(() => {});
    try {
      if (await mayNotify()) sendNotification({ title, body });
    } catch {
      // No notifications here: the alert in the window still shows.
    }
  }

  function alertNeededSpot(s: Spot) {
    if (!s.band || Date.now() - new Date(s.time).getTime() > NEEDED_FRESH_MS) return;
    if (settings && !spotAllowed(s, settings.cluster, myCall())) return;
    const detail = `${s.country ?? ""} · ${s.freq_khz.toFixed(1)} at ${hhmmUtc(s.time)}`;
    alertNeeded({ call: s.call, dxcc: s.dxcc, band: s.band, mode: spotMode(s.band, s.freq_khz, s.comment), cont: s.cont, cqz: s.cqz, country: s.country }, detail, s);
  }

  // The window: small in Minimal, back as it was in the others.
  let windowMode = viewMode.mode;
  $effect(() => {
    const mode = viewMode.mode;
    if (mode === windowMode) return;
    const was = windowMode;
    windowMode = mode;
    if (mode !== "minimal") spottedAlert = null;
    (mode === "minimal" ? enterMinimal() : was === "minimal" ? leaveMinimal() : Promise.resolve()).catch((e) =>
      say(`Couldn't resize the window: ${errorText(e)}`, true),
    );
  });
  onMount(() => {
    if (viewMode.mode === "minimal") applyMinimal().catch(() => {});
    // Settings › DX cluster's Test the alert: a made-up spot of your call.
    const test = () =>
      showSpotted(
        { time: new Date().toISOString(), freq_khz: 14025, call: myCall() || "VK2YI", spotter: "W3LPL-#", comment: "CW 24 dB 22 WPM CQ (a test)", band: "20m" } as Spot,
        true,
      );
    window.addEventListener("qsox-test-spotted-alert", test);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unlisten = getCurrentWindow().onResized(() => {
      if (viewMode.mode !== "minimal") return;
      clearTimeout(timer);
      timer = setTimeout(() => viewMode.mode === "minimal" && rememberMinimalSize().catch(() => {}), 500);
    });
    return () => {
      clearTimeout(timer);
      unlisten.then((f) => f());
      window.removeEventListener("qsox-test-spotted-alert", test);
    };
  });

  /** The spots to show: the cluster's, less the bands and modes hidden in Settings. */
  let visibleSpots = $derived.by(() => {
    const cfg = settings?.cluster;
    if (!cfg || (!cfg.hide_bands.length && !cfg.hide_modes.length)) return spots;
    const mine = view?.setup.station.callsign || settings?.station.callsign || "";
    return spots.filter((s) => spotAllowed(s, cfg, mine));
  });

  /** Log in to the DX cluster under another name (after a clash with another program), and keep it. */
  async function useClusterLogin(login: string) {
    if (!settings) return;
    try {
      settings.cluster = { ...settings.cluster, callsign: login };
      clusterStatus = await api.clusterConnect($state.snapshot(settings.cluster));
      say(`DX cluster: logging in as ${login} from now on`);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** Open Settings on one of its tabs (the DX cluster tile's cog does). */
  function openSettings(tab: SettingsSection) {
    setupDialog = { log: view ? { initial: view.setup, isNew: false } : null, tab };
  }

  /** When each DXpedition call and band was last announced, so a busy one isn't repeated. */
  const dxpedAlerted = new Map<string, number>();
  const DXPED_REALERT_MS = 30 * 60_000;

  /** DXpeditions spotted in the last half hour, the latest spot of each: the toolbar's notice
   * goes round them in turn when it has nothing else to say. Needed ones come first. */
  type DxTick = { spot: Spot; need: "country" | "band" | null };
  let dxTicker = $state<DxTick[]>([]);
  let tickerIndex = $state(0);
  const DXPED_SHOW_MS = 30 * 60_000;
  /** How long a message holds the notice before the DXpeditions come back. */
  const NOTICE_MS = 12_000;
  const NOTICE_ERROR_MS = 30_000;
  let noticeAt = $state(0);
  let now = $state(Date.now());
  /** WSJT-X: whether it's listened for, and when it was last heard. */
  let wsjtx = $state<WsjtxStatus | null>(null);
  /** WSJT-X says it's there every 15 seconds: heard within a minute is receiving. */
  let wsjtxLive = $derived(!!wsjtx?.last_heard && now - wsjtx.last_heard < 60_000);
  let showNotice = $derived(!!notice && now - noticeAt < (noticeIsError ? NOTICE_ERROR_MS : NOTICE_MS));
  let dxTick = $derived(dxTicker.length ? dxTicker[tickerIndex % dxTicker.length] : null);

  /** Keep the DXpedition list for the notice: add (or refresh) a DXpedition when it's spotted, and
   * bring one to a country, or on a band, not yet in the log to the front at once. */
  function alertDxpedition(s: Spot) {
    if (!s.dxpedition) return;
    if (settings && !spotAllowed(s, settings.cluster, myCall())) return;
    let need: DxTick["need"] = null;
    if (view?.contest.general && s.dxcc != null) {
      const ix = needIndex(view.qsos);
      if (!ix.dxcc.has(s.dxcc)) need = "country";
      else if (s.band && !ix.dxccBand.has(`${s.dxcc}|${s.band}`)) need = "band";
    }
    const rest = dxTicker.filter((t) => t.spot.call !== s.call);
    const item = { spot: s, need };
    dxTicker = need ? [item, ...rest.filter((t) => t.need), ...rest.filter((t) => !t.need)] : [...rest, item];
    if (!need) return;
    const k = `${s.call}|${s.band}`;
    if (Date.now() - (dxpedAlerted.get(k) ?? 0) < DXPED_REALERT_MS) return;
    dxpedAlerted.set(k, Date.now());
    // Newly needed: shown now, over any message.
    tickerIndex = 0;
    noticeAt = 0;
  }

  /** Every few seconds: drop DXpeditions not spotted lately, and show the next. */
  function turnTicker() {
    now = Date.now();
    const cutoff = now - DXPED_SHOW_MS;
    const kept = dxTicker.filter((t) => new Date(t.spot.time).getTime() >= cutoff);
    if (kept.length !== dxTicker.length) dxTicker = kept;
    if (!showNotice && dxTicker.length > 1) tickerIndex = (tickerIndex + 1) % dxTicker.length;
  }

  function tickText(t: DxTick): string {
    const s = t.spot;
    const need = t.need === "country" ? " · NEW COUNTRY" : t.need === "band" ? ` · NEW ON ${s.band}` : "";
    return `${s.call} ${s.dxpedition?.entity ?? ""} · ${s.freq_khz.toFixed(1)} ${s.band ?? ""} at ${hhmmUtc(s.time)}${need}`;
  }

  const hhmmUtc = (iso: string) => new Date(iso).toISOString().slice(11, 16) + "Z";

  /** Show `v`. `change`, when it's all that changed (a contact logged, edited or deleted), goes to
   * popped-out windows in place of the whole log, which they'd otherwise fetch again each time. */
  function setView(v: LogView, change?: Changed) {
    if (v.path !== view?.path) {
      range = { from: "", to: "" };
      // A POTA log opens in the POTA view; another log leaves it.
      viewForLog(v.contest.number_rules === "pota");
    }
    view = v;
    logVersion++;
    if (popped.length) emit(LOG_CHANGED_EVENT, change ?? null);
  }

  // A park log's references, looked up online and kept with their maps whenever it's opened or they change, so
  // they're there in the field. Without a connection nothing happens: the Park tile says to refresh at home.
  let parkRefsKey = $derived(view?.contest.number_rules === "pota" ? parkRefs(view.setup.sent_number).join(",") : "");
  $effect(() => {
    const refs = parkRefsKey;
    if (refs)
      api
        .parkPrepare(refs.split(","))
        .then((r) => r.some((x) => x.info) && parkData.version++)
        .catch(() => {});
  });

  // The title bar moves the window from anywhere that isn't a control: its words, the readouts and the gaps
  // between, not only the elements marked for it (Tauri drags only by the very element pressed). Double-click
  // maximises, as a title bar does.
  const NOT_FOR_DRAGGING = "button, a, input, select, textarea, label, [role=menuitem], [role=tab], [contenteditable], .clock, .hue";
  function dragTitleBar(e: MouseEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest(NOT_FOR_DRAGGING)) return;
    e.preventDefault();
    getCurrentWindow().startDragging().catch(() => {});
  }
  function maximiseTitleBar(e: MouseEvent) {
    if ((e.target as HTMLElement).closest(NOT_FOR_DRAGGING)) return;
    getCurrentWindow().toggleMaximize().catch(() => {});
  }

  /** Edit the most recent contact. */
  function editLast() {
    const last = view?.qsos.at(-1);
    if (last) editRow = last;
  }

  /** The band on the entry line, for the conditions to outline. */
  let entryBand = $state("");

  /**
   * A band clicked (in the conditions or on the entry line): tune the radio to where you last
   * operated on it; else change the entry line's band, unless the radio sets that.
   */
  async function goToBand(b: string) {
    if (!view) return;
    const last = [...view.qsos].reverse().find((q) => q.band === b && q.freq_khz);
    const khz = last?.freq_khz ?? null;
    if (khz != null) {
      try {
        if (await api.rigTune(khz * 1000, view.contest.general ? last!.mode : null)) return;
      } catch (e) {
        say(`Couldn't tune the radio to ${b}: ${errorText(e)}`, true);
        return;
      }
    }
    if (!entry?.chooseBand(b))
      say(`Change band on the radio: there's no contact on ${b} in this log to tune back to, and the radio sets the band.`);
    else refocus();
  }

  /** Panels in windows of their own, so the side column leaves them out. */
  let popped = $state<PanelId[]>([]);
  // A map in its own window draws the path to the call being typed here.
  $effect(() => {
    const place = check?.place ?? null;
    if (popped.includes("map")) emit(TYPED_PLACE_EVENT, place).catch(() => {});
  });

  /** Mission control: a dashboard in a window of its own, for a second screen or a projector. */
  async function openMission() {
    const open = await WebviewWindow.getByLabel("panel-mission");
    if (open) return open.setFocus();
    const win = new WebviewWindow("panel-mission", { url: "index.html?panel=mission", title: "QSOXchange · Mission control", width: 1500, height: 900 });
    win.once("tauri://error", (e) => say(`Couldn't open mission control: ${e.payload}`, true));
  }

  /** A HUD (as VK Contest Analyzer has them): a small window kept on top of every other. The mini HUD's score, rate and
   * time since the last contact, or the operator HUD's operators. */
  async function openHud(which: "hud" | "ophud") {
    const label = `panel-${which}`;
    const open = await WebviewWindow.getByLabel(label);
    if (open) return open.setFocus();
    const win = new WebviewWindow(label, {
      url: `index.html?panel=${which}`,
      title: which === "hud" ? "QSOXchange HUD" : "QSOXchange · Operators",
      width: which === "hud" ? 300 : 460,
      height: which === "hud" ? 170 : 220,
      alwaysOnTop: true,
      minimizable: false,
    });
    win.once("tauri://error", (e) => say(`Couldn't open the HUD: ${e.payload}`, true));
  }

  /** The DX cluster window's width: room for its mode, time, spotter and comment columns. */
  const CLUSTER_WIDTH = 860;

  /** The chat window's size when it first opens. */
  const CHAT_SIZE = { width: 440, height: 620 };

  /** `behind`: opened by QSOXchange itself (the chat at start), without taking the keyboard from the log. */
  async function popOut(id: PanelId, behind = false) {
    const label = `panel-${id}`;
    const open = await WebviewWindow.getByLabel(label);
    if (open) return open.setFocus();
    const win = new WebviewWindow(label, {
      url: `index.html?panel=${id}`,
      title: `QSOXchange · ${PANEL_TITLES[id]}`,
      width: id === "map" ? 900 : id === "chat" ? CHAT_SIZE.width : id === "cluster" ? CLUSTER_WIDTH : id === "dxped" ? 380 : 320,
      height: id === "bands" ? 420 : id === "map" ? 420 : id === "chat" ? CHAT_SIZE.height : 560,
      focus: !behind,
    });
    // The DX cluster comes back at the size it was last, but no narrower than it needs for every column. Looked at
    // again a moment later: the saved size can be put back just after the window appears, over the first look.
    if (id === "cluster") {
      const widen = async () => {
        try {
          const size = (await win.innerSize()).toLogical(await win.scaleFactor());
          if (size.width < CLUSTER_WIDTH) await win.setSize(new LogicalSize(CLUSTER_WIDTH, Math.max(size.height, 560)));
        } catch {
          // Left as it is.
        }
      };
      win.once("tauri://created", () => {
        widen();
        setTimeout(widen, 500);
      });
    }
    // The chat comes back at the size it was last; one stretched taller than most of the screen goes back to its own.
    if (id === "chat")
      win.once("tauri://created", async () => {
        try {
          const [size, screen] = await Promise.all([win.innerSize(), currentMonitor()]);
          if (screen && size.height > screen.size.height * 0.7) await win.setSize(new LogicalSize(CHAT_SIZE.width, CHAT_SIZE.height));
        } catch {
          // Left as it is.
        }
      });
    popped = [...popped, id];
    const back = () => (popped = popped.filter((p) => p !== id));
    win.once("tauri://destroyed", back);
    win.once("tauri://error", (e) => {
      back();
      say(`Couldn't open the ${PANEL_TITLES[id]} window: ${e.payload}`, true);
    });
  }

  /** The side column's width, dragged by its edge and remembered. */
  const SIDE_KEY = "qsoxchange.sideWidth";
  /** The narrowest the side column goes: room for its panels' words. */
  const SIDE_MIN = 318;
  const SIDE_MAX = 700;
  function savedSide(): number {
    try {
      const w = Number(localStorage.getItem(SIDE_KEY));
      return w >= SIDE_MIN && w <= SIDE_MAX ? w : SIDE_MIN;
    } catch {
      return SIDE_MIN;
    }
  }
  let sideWidth = $state(savedSide());

  function dragSide(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startW = sideWidth;
    const move = (m: PointerEvent) => {
      sideWidth = Math.round(Math.min(SIDE_MAX, Math.max(SIDE_MIN, startW + startX - m.clientX)));
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      try {
        localStorage.setItem(SIDE_KEY, String(sideWidth));
      } catch {
        // Not stored: the width lasts until the app closes.
      }
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
  }

  function nudgeSide(e: KeyboardEvent) {
    const step = e.shiftKey ? 40 : 10;
    if (e.key === "ArrowLeft") sideWidth = Math.min(SIDE_MAX, sideWidth + step);
    else if (e.key === "ArrowRight") sideWidth = Math.max(SIDE_MIN, sideWidth - step);
    else return;
    e.preventDefault();
    try {
      localStorage.setItem(SIDE_KEY, String(sideWidth));
    } catch {
      // Not stored.
    }
  }

  async function refocus() {
    await tick();
    entry?.focusCall();
  }

  onMount(() => {
    const unlisten = listen<RigStatus>(RIG_STATUS_EVENT, (e) => (rig = e.payload));
    // A log double-clicked while QSOXchange is open.
    const unlistenClose = listen<string>(CONFIRM_CLOSE_EVENT, (e) => (closeAsk = e.payload));
    // On the main logger: a field logger asking to pair, the ask ending, and what one sent.
    const unlistenPairAsk = listen<PairRequest>(PAIR_REQUEST_EVENT, (e) => (pairAsks = [...pairAsks, e.payload]));
    const unlistenPairClosed = listen<{ id: number }>(PAIR_CLOSED_EVENT, (e) => (pairAsks = pairAsks.filter((a) => a.id !== e.payload.id)));
    const unlistenReceived = listen<HandoffReceived>(HANDOFF_RECEIVED_EVENT, (e) => {
      const r = e.payload;
      if (r.view) setView(fillView(r.view));
      const n = r.added === 1 ? "1 new contact" : `${r.added.toLocaleString()} new contacts`;
      say(r.added ? `${r.device_name || "A field logger"} sent ${n}` : `${r.device_name || "A field logger"} sent “${r.log_name}” again: nothing new`);
      // Said in a window too, with the log to open, unless they went into the log that's open.
      if (!r.view && r.added > 0) received = r;
      refreshDatabase().catch(() => {});
    });
    // Newer lists from the main logger or a field logger: in use already; the log's countries follow a new
    // country file.
    const unlistenLists = listen<{ got: string[] }>(HANDOFF_LISTS_EVENT, async (e) => {
      if (!notice) say(`Brought over from the other computer: the newer ${e.payload.got.join(" and ")}`);
      if (e.payload.got.includes("country file")) {
        const v = await api.getLog().catch(() => null);
        if (v) setView(v);
      }
    });
    const unlistenOpen = listen(OPEN_FILE_EVENT, async () => {
      const path = await api.takePendingOpen();
      if (path) await openPath(path);
    });
    const unlistenSpots = listen<Spot>(CLUSTER_SPOT_EVENT, (e) => {
      noteOwnSpot(e.payload);
      alertDxpedition(e.payload);
      alertNeededSpot(e.payload);
      const cutoff = Date.now() - KEEP_SPOTS_MS;
      const kept = spots.length && new Date(spots[0].time).getTime() < cutoff
        ? spots.filter((s) => new Date(s.time).getTime() >= cutoff)
        : spots;
      spots = [...kept.slice(-(KEEP_SPOTS - 1)), e.payload];
    });
    const unlistenCluster = listen<ClusterStatus>(CLUSTER_STATUS_EVENT, (e) => (clusterStatus = e.payload));
    const unlistenHeard = listen<HeardReport[]>(HEARD_REPORTS_EVENT, (e) => (heard = [...heard, ...e.payload].slice(-5000)));
    const unlistenHeardStatus = listen<HeardStatus>(HEARD_STATUS_EVENT, (e) => (heardStatus = e.payload));
    const unlistenClubLog = listen<string>(CLUBLOG_ERROR_EVENT, (e) => say(e.payload, true));
    // A contact sent to Club Log as it was logged: mark it in the log.
    const unlistenClubLogSent = listen<number[]>(CLUBLOG_SENT_EVENT, (e) => {
      if (!view) return;
      const sent = new Set(e.payload);
      if (!view.qsos.some((r) => sent.has(r.id))) return;
      setView({ ...view, qsos: view.qsos.map((r) => (sent.has(r.id) ? { ...r, clublog_sent: true } : r)) });
    });
    // The same for the QRZ Logbook and LoTW.
    const markSent = (ids: number[], mark: (r: QsoRow) => QsoRow) => {
      if (!view) return;
      const sent = new Set(ids);
      if (!view.qsos.some((r) => sent.has(r.id))) return;
      setView({ ...view, qsos: view.qsos.map((r) => (sent.has(r.id) ? mark(r) : r)) });
    };
    const unlistenQrzSent = listen<number[]>(QRZ_SENT_EVENT, (e) => markSent(e.payload, (r) => ({ ...r, qrz_sent: true })));
    const unlistenLotwSent = listen<number[]>(LOTW_SENT_EVENT, (e) => markSent(e.payload, (r) => ({ ...r, lotw_sent: "Y" })));
    const unlistenEqslSent = listen<number[]>(EQSL_SENT_EVENT, (e) => markSent(e.payload, (r) => ({ ...r, eqsl_sent: "Y" })));
    const unlistenUseSpot = listen<Spot>(USE_SPOT_EVENT, (e) => entry?.workSpot(e.payload));
    const unlistenBand = listen<string>(GO_TO_BAND_EVENT, (e) => goToBand(e.payload));
    const unlistenLookup = listen<Spot>(LOOKUP_SPOT_EVENT, (e) => (lookupSpot = e.payload));
    const unlistenSettings = listen<"cluster">(OPEN_SETTINGS_EVENT, (e) => openSettings(e.payload));
    // Sharing this computer's log: what the others change, and who has joined.
    const unlistenShared = listen<{ by: string; change: Changed }>(SHARED_CHANGE_EVENT, (e) => {
      const change = fillChanged(e.payload.change);
      if (view) setView(applyChange(view, change), change);
    });
    const unlistenOnline = listen<string[]>(SHARED_ONLINE_EVENT, (e) => (sharedOperators = e.payload));
    const unlistenAdifBackup = listen<string>(ADIF_BACKUP_ERROR_EVENT, (e) => say(e.payload, true));
    const unlistenDecode = listen<WsjtxDecode>(WSJTX_DECODE_EVENT, (e) => {
      const d = e.payload;
      alertNeeded(
        { call: d.call, dxcc: d.dxcc, band: d.band, mode: d.mode, cont: d.cont, cqz: d.cqz, country: d.country },
        `${d.country ?? ""} · ${d.mode} ${d.snr > 0 ? "+" : ""}${d.snr} dB${d.grid ? ` · ${d.grid}` : ""}`,
        null,
      );
    });
    // A call clicked in WSJT-X or JTDX: into the Call box, for its heading (and the rotator) and details.
    const unlistenDxCall = listen<WsjtxDxCall>(WSJTX_DX_CALL_EVENT, (e) => entry?.useDigitalCall(e.payload.call, e.payload.grid));
    const unlistenWsjtx = listen<WsjtxQso>(WSJTX_QSO_EVENT, (e) => logWsjtx(e.payload));
    api.wsjtxStatus().then((s) => (wsjtx = s)).catch(() => {});
    const unlistenWsjtxStatus = listen<WsjtxStatus>(WSJTX_STATUS_EVENT, (e) => (wsjtx = e.payload));
    const ticker = setInterval(turnTicker, 6000);
    api.shareStatus().then((s) => (sharedOperators = s.operators)).catch(() => {});
    // Joined to another computer's log: its changes arrive here.
    remoteHandlers.changed = (raw) => {
      const change = fillChanged(raw);
      if (view) setView(applyChange(view, change), change);
    };
    remoteHandlers.reload = async () => {
      try {
        const v = await api.getLog();
        if (v) setView(v);
        else {
          view = null;
          say("The host has closed the log", true);
        }
      } catch (e) {
        say(errorText(e), true);
      }
    };
    remoteHandlers.lost = () => say("Lost the host. Trying to join again…", true);
    remoteHandlers.closed = (why) => {
      view = null;
      say(why, true);
    };
    api.startupMark("page running");
    (async () => {
      try {
        // All asked for at once: none waits on another.
        const [list, loaded, ver, rigNow, clusterNow, spotsNow, heardNow, heardStatusNow, db, current, handed] = await Promise.all([
          api.listContests(),
          api.getSettings(),
          api.appVersion(),
          api.rigStatus(),
          api.clusterStatus(),
          api.clusterSpots(),
          api.heardReports(),
          api.heardStatus(),
          api.databaseStatus(),
          api.getLog(),
          api.takePendingOpen(),
        ]);
        contests = list.contests;
        contestErrors = list.errors;
        settings = loaded;
        // A new install: the setup guide first. Not in the field view, whose quick start asks for the call, and the
        // rest (logbooks, the cluster, backups) can wait for Settings.
        if (!settings.welcome_done && !fieldView) welcomeWizard = true;
        version = ver;
        rig = rigNow;
        clusterStatus = clusterNow;
        spots = spotsNow;
        heard = heardNow;
        heardStatus = heardStatusNow;
        // Spots of your call from before the app opened show in the info tile, without an alert.
        ownSpots = spots.filter((o) => isMyCall(o.call, myCall())).slice(-50);
        database = db;
        if (handed) {
          // A file double-clicked to start QSOXchange comes first.
          await openPath(handed);
        } else if (current) {
          setView(current);
        } else if (database?.last_path && opensDatabaseAtStart()) {
          // Straight back to work: the database used last time, and its most recently used log.
          await openDatabase(database.last_path, false);
          const last = database?.path ? database.logs[0] : undefined;
          if (last) await openLogById(last.id);
        }
        api.startupMark(view ? `log shown (${view.qsos.length} contacts)` : "ready");
        started = true;
        // The chat in its own window, as Settings › Chat asks: once this window is up, so the two
        // don't start at once.
        if (settings.welcome_done && settings.chat.enabled && settings.chat.pop_out !== false) setTimeout(() => popOut("chat", true), 1500);
        refocus();
      } catch (e) {
        say(errorText(e), true);
        started = true;
      }
      refreshLookupFiles();
      // DXpeditions spotted before the app opened, for the notice (no older than it shows).
      const recent = Date.now() - DXPED_SHOW_MS;
      for (const s of spots) if (s.dxpedition && new Date(s.time).getTime() >= recent) alertDxpedition(s);
      // A little after starting, so it doesn't hold anything up.
      if (settings?.check_updates) setTimeout(lookForUpdate, 8000);
      // And again every few hours, for a QSOXchange left running for days.
      setInterval(() => settings?.check_updates && lookForUpdate(), UPDATE_EVERY_MS);
      // The storm watch: soon after starting, and every 15 minutes.
      setTimeout(() => void watchStorms(), 12_000);
      setInterval(() => void watchStorms(), STORM_EVERY_MS);
      // Lightning detected near you, more often: once Blitzortung has agreed.
      if (LIGHTNING_ALLOWED) setInterval(() => void watchLightning(), LIGHTNING_EVERY_MS);
    })();
    return () => {
      unlisten.then((f) => f());
      unlistenClose.then((f) => f());
      unlistenOpen.then((f) => f());
      unlistenPairAsk.then((f) => f());
      unlistenPairClosed.then((f) => f());
      unlistenReceived.then((f) => f());
      unlistenLists.then((f) => f());
      unlistenSpots.then((f) => f());
      unlistenCluster.then((f) => f());
      unlistenClubLog.then((f) => f());
      unlistenClubLogSent.then((f) => f());
      unlistenQrzSent.then((f) => f());
      unlistenWsjtxStatus.then((f) => f());
      unlistenLotwSent.then((f) => f());
      unlistenEqslSent.then((f) => f());
      unlistenHeard.then((f) => f());
      unlistenHeardStatus.then((f) => f());
      unlistenUseSpot.then((f) => f());
      unlistenBand.then((f) => f());
      unlistenLookup.then((f) => f());
      unlistenSettings.then((f) => f());
      unlistenShared.then((f) => f());
      unlistenOnline.then((f) => f());
      unlistenWsjtx.then((f) => f());
      unlistenDecode.then((f) => f());
      unlistenDxCall.then((f) => f());
      unlistenAdifBackup.then((f) => f());
      clearInterval(ticker);
      remoteHandlers.changed = remoteHandlers.reload = remoteHandlers.closed = remoteHandlers.lost = undefined;
    };
  });

  /** Pick up contests' code lists after one is downloaded or imported. */
  async function reloadContests() {
    const list = await api.listContests();
    contests = list.contests;
    contestErrors = list.errors;
  }

  /** Lookup files older than this are downloaded again at startup. */
  const LOOKUP_MAX_AGE_MS = 7 * 24 * 3_600_000;

  type FileStatus = { count: number; updated: string | null };

  const stale = (s: FileStatus) =>
    !s.count || !s.updated || Date.now() - new Date(s.updated).getTime() > LOOKUP_MAX_AGE_MS;

  /** Download the country file and MASTER.SCP in the background when missing or a week old. */
  async function refreshLookupFiles() {
    const done: string[] = [];
    const failed: string[] = [];
    const update = async (name: string, status: () => Promise<FileStatus>, download: () => Promise<unknown>) => {
      try {
        if (!stale(await status())) return;
        await download();
        done.push(name);
      } catch {
        failed.push(name);
      }
    };
    await Promise.all([
      update("country file", api.ctyStatus, api.ctyDownload),
      update("MASTER.SCP", api.scpStatus, api.scpDownload),
      // POTA's, VKFF's and AUSParks' lists of parks (10 MB in all), so a park typed for park-to-park is named in the
      // field: only for someone with a park log, or who has downloaded the lists (Settings › Code and park lists), so
      // they stay up to date.
      api
        .potaListStatus()
        .then((s) => s.count > 0 || database?.logs.some((l) => l.contest_id === "pota") || view?.contest.number_rules === "pota")
        .catch(() => false)
        .then((wanted) => (wanted ? update("park lists", api.potaListStatus, api.potaListDownload) : undefined)),
    ]);
    // Code lists (e.g. the VK Shires list) change about once a year: only fetch missing ones.
    const lists = await api.codeLists().catch(() => []);
    for (const l of lists.filter((l) => !l.count && l.url)) {
      try {
        await api.codeListDownload(l.file);
        done.push(`${l.contests.join(", ")} list`);
      } catch {
        failed.push(`${l.contests.join(", ")} list`);
      }
    }
    const newList = done.some((d) => d.endsWith(" list"));
    if (newList) await reloadContests();
    if (done.includes("country file") || newList) {
      const v = await api.getLog().catch(() => null);
      if (v) setView(v);
    }
    if (failed.length) say(`Couldn't download the ${failed.join(" or ")}: try again from Settings`, true);
    // Don't cover a message about the log itself.
    else if (done.length && !notice) say(`Updated the ${done.join(" and ")}`);
  }

  /** A new log's setup: the first contest from today, or a contest chosen from what's on, from its start. */
  function newLogSetup(contest: ContestDef | undefined = contests[0], start?: Date): LogSetup {
    const today = new Date();
    const date = `${today.getUTCFullYear()}-${pad(today.getUTCMonth() + 1)}-${pad(today.getUTCDate())}`;
    return {
      contest_id: contest?.id ?? "",
      start: (start ?? new Date(`${date}T${contest?.default_start_utc ?? "00:00"}:00Z`)).toISOString(),
      station: settings ? { ...settings.station } : emptyStation(),
      sent_number: "",
      serial_per_band: contest?.serial_per_band ?? false,
      utc_offset_minutes: -today.getTimezoneOffset(),
      location: "",
      categories: Object.fromEntries((contest?.categories ?? []).map((c) => [c.key, c.default])),
      bonus_bands: {},
      soapbox: "",
      generic: {
        name: "",
        duration_minutes: contest?.duration_minutes ?? 0,
        bands: contest?.generic ? [...contest.bands] : [],
        cipher: "",
        cipher_label: "",
        include_rst: true,
      },
    };
  }

  function withExt(path: string, ext: string) {
    return path.toLowerCase().endsWith(`.${ext}`) ? path : `${path}.${ext}`;
  }

  /** The database state again, e.g. after a log is renamed or imported. */
  async function refreshDatabase() {
    database = await api.databaseStatus();
  }

  /** Open a database (the default place if none; made first if `create`), then the chooser follows. */
  async function openDatabase(path: string | null, create: boolean) {
    try {
      database = await api.databaseOpen(path, create);
      view = null;
      say(create && !path ? "Your database is ready" : "Database opened");
      if (pendingImport) {
        // A log file was double-clicked before the database was open.
        const file = pendingImport;
        pendingImport = null;
        await importLog(file);
      }
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** Documents/QSOXchange, where the database windows start; none if it can't be made. */
  async function databaseFolder() {
    return api.databaseFolder().catch(() => null);
  }

  async function pickDatabase() {
    const where = await databaseFolder();
    const path = await open({ title: "Open your database", defaultPath: where?.folder, filters: DB_FILTER, multiple: false, directory: false });
    if (path) await openDatabase(path, false);
  }

  async function createDatabaseElsewhere() {
    const where = await databaseFolder();
    const defaultPath = where ? `${where.folder}${where.folder.includes("\\") ? "\\" : "/"}${where.new_name}` : "QSOXchange.qsodb";
    const path = await save({ title: "Create a database", defaultPath, filters: DB_FILTER });
    if (path) await openDatabase(withExt(path, "qsodb"), true);
  }

  async function openLogById(id: number) {
    try {
      setView(await api.logOpen(id));
      chooserDialog = false;
      quickStart = false;
      await refreshDatabase();
      say("Log opened");
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The field view's quick start, over the log (＋) or from the opening screen. */
  let quickStart = $state(false);
  /** The database couldn't be opened from the opening screen: the page to choose or make one instead. */
  let quickHidden = $state(false);
  /** The last log is back (or there was none to bring back): until then the opening screen would only flash up. */
  let started = $state(false);
  let showQuick = $derived(fieldView && started && !quickHidden && quickStart);
  /** The field view's opening screen, while no log is open. */
  let showHome = $derived(fieldView && started && !quickHidden && !view && !quickStart);
  // A phone's Back goes from the quick start to the log, or the opening screen.
  $effect(() => {
    if (showQuick) return onBack(() => (quickStart = false));
  });

  /** Out in the field there's no choosing a database: the one used last, or a new one in the usual place. */
  async function quickDatabase() {
    if (!database?.path) await openDatabase(database?.last_path ?? null, true);
  }

  /** Settings from the quick start, before any log: pairing with the main logger needs the database open. */
  async function quickSettings() {
    await quickDatabase();
    openSetup();
  }

  /** The opening screen's Pair with your main logger. */
  async function homePair() {
    await quickDatabase();
    if (!database?.path) throw new Error(notice || "Your database couldn't be opened.");
    openSettings("devices");
  }

  /** The opening screen's Open a log: the logs in the database, or where to choose a database if it won't open. */
  async function homeOpen() {
    await quickDatabase();
    if (database?.path) await openLog();
    else quickHidden = true;
  }

  /** The opening screen's Everyday log: the one used last, or a new one. */
  async function homeEveryday(call: string, grid: string) {
    const contest = contests.find((c) => c.id === "general");
    if (!contest) throw new Error("This version has no everyday log type.");
    await quickDatabase();
    const had = database?.logs
      .filter((l) => l.contest_id === contest.id)
      .sort((a, b) => (b.opened ?? b.created).localeCompare(a.opened ?? a.created))[0];
    if (had) {
      await openLogById(had.id);
      if (!view) throw new Error(notice || "The log couldn't be opened.");
      return;
    }
    const setup = newLogSetup(contest, new Date());
    setup.station = { ...setup.station, callsign: call, locator: grid };
    await quickCreate(setup, contest.name);
  }

  /** Connect to the radio in the settings again, now (it's tried again by itself too). */
  async function reconnectRig() {
    if (settings) await api.rigConnect($state.snapshot(settings.rig) as Settings["rig"]);
  }

  async function quickCreate(setup: LogSetup, name: string) {
    await quickDatabase();
    // The quick start covers the status line, so what went wrong is said on it.
    if (!database?.path) throw new Error(notice || "Your database couldn't be opened.");
    const before = view?.path;
    await createLog(setup, name);
    if (!view || view.path === before) throw new Error(notice || "The log couldn't be made.");
    quickStart = false;
  }

  async function createLog(setup: LogSetup, name: string) {
    try {
      setView(await api.logCreate(name, setup));
      setupDialog = null;
      chooserDialog = false;
      if (settings) {
        settings.station = { ...setup.station };
        await api.saveSettings($state.snapshot(settings) as Settings);
      }
      await refreshDatabase();
      say(`Log “${name}” created`);
      refocus();
      offerSelfSpot();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The offer to spot yourself, when a park log is started with the internet there: the references to spot. */
  let selfSpot = $state<string[] | null>(null);
  /** What's being typed now: the call, or the box with the cursor in it (the field view keeps its call to itself). */
  const typingNow = () =>
    typedCall.trim() || (document.activeElement instanceof HTMLInputElement ? document.activeElement.value.trim() : "");
  /** A new park log: if a spotting service can be reached, ask about spotting yourself. Logging doesn't wait for the
   * answer, and once it's under way the offer is only a line, not a window over the entry line. */
  async function offerSelfSpot() {
    if (view?.contest.number_rules !== "pota") return;
    const path = view.path;
    const parks = parkRefs(view.setup.sent_number);
    // A call left on the entry line from the log before isn't logging under way.
    const before = typingNow();
    const refs = await api.parkSpottable(parks).catch(() => []);
    if (view?.path !== path) return;
    if (!refs.length) {
      if (parks.some((p) => parkProgram(p) === "POTA")) say("POTA can't be reached just now: Spot me, under Park activation, when it can");
      return;
    }
    const typing = typingNow();
    if ((typing && typing !== before) || view.qsos.length)
      say("You're online: Spot me, under Park activation, tells the hunters you're on the air");
    else selfSpot = refs;
  }

  /** Add a single-log file to the database as a new log, and open it. */
  async function importLog(path: string) {
    try {
      if (/\.s3db$/i.test(path)) {
        const done = await api.logImportN1mm(path);
        database = done.database;
        const contacts = done.logs.reduce((n, l) => n + l.summary.imported, 0);
        const names = done.logs.map((l) => `“${l.name}”`).join(", ");
        say(
          `Imported ${contacts} contacts into ${done.logs.length} log${done.logs.length === 1 ? "" : "s"}: ${names}.` +
            (done.skipped.length ? ` Skipped: ${done.skipped.join("; ")}.` : "") +
            " The database itself is unchanged.",
          done.skipped.length > 0,
        );
        // The newest contest is the one to look at; the rest are in the list.
        await openLogById(done.logs[done.logs.length - 1].id);
        return;
      }
      if (/\.adi[f]?$/i.test(path)) {
        const done = await api.logImportAdif(path);
        database = done.database;
        const s = done.summary;
        const skipped = s.duplicates + s.not_in_contest + s.unreadable;
        say(
          `Imported ${s.imported} contacts of ${done.contest} into “${done.name}”` +
            (skipped ? `; ${skipped} skipped` : "") +
            ". The file itself is unchanged.",
        );
        await openLogById(done.id);
        return;
      }
      const done = await api.logImport(path);
      database = done.database;
      say(`Imported ${fileName(path)}; the file itself is unchanged`);
      await openLogById(done.id);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function importFile() {
    const path = await open({ title: "Import a log file", filters: LOG_FILE_FILTER, multiple: false, directory: false });
    if (path) await importLog(path);
  }

  async function renameLog(id: number, name: string) {
    try {
      await api.logRename(id, name);
      await refreshDatabase();
      if (view && view.path.endsWith(`#${id}`)) setView((await api.getLog()) ?? view);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** Pin a log to the top of the list (kept in the database), or unpin it. */
  async function pinLog(id: number, pinned: boolean) {
    try {
      await api.logPin(id, pinned);
      await refreshDatabase();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function deleteLog(id: number) {
    try {
      const closing = !!view && view.path.endsWith(`#${id}`);
      await api.logDelete(id);
      if (closing) view = null;
      await refreshDatabase();
      say("Log removed from the list; its contacts stay in the database file");
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function saveSetup(setup: LogSetup, name: string) {
    if (setupDialog?.log?.isNew) return createLog(setup, name);
    try {
      setView(await api.updateSetup(setup));
      setupDialog = null;
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** A rover has moved: send the new code (e.g. shire) from the next contact on. */
  async function moveTo(code: string) {
    if (!view) return;
    try {
      setView(await api.updateSetup({ ...view.setup, sent_number: code }));
      moveDialog = false;
      say(view?.contest.number_rules === "pota" ? `Now at ${code}: the next contacts are from there` : `Now sending ${code}`);
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The Open log button: choose from the database's logs, opening the database first if need be. */
  async function openLog() {
    if (!database?.path) {
      if (database?.last_path) return openDatabase(database.last_path, false);
      return pickDatabase();
    }
    // Read afresh: a hand-off, or another window, may have added a log since.
    await refreshDatabase().catch(() => {});
    chooserDialog = true;
  }

  /** New log: it goes in the database, so that has to be open. */
  function newLog(contest?: ContestDef, start?: Date) {
    if (!database?.path) {
      say("Open your database first: the new log is made in it", true);
      return;
    }
    setupDialog = { log: { initial: contest ? newLogSetup(contest, start) : newLogSetup(), isNew: true } };
  }

  /** Something the system handed over: a database, or a single-log file to import. */
  async function openPath(path: string) {
    const p = path.toLowerCase();
    if (p.endsWith(".qsodb")) return openDatabase(path, false);
    if (database?.path) return importLog(path);
    // A log file with no database open yet: import it once the database is.
    pendingImport = path;
    say(`Open or create your database, and ${fileName(path)} will be imported into it`);
  }

  /** A new country, band or mode just logged, being celebrated. */
  let celebration = $state<Celebration | null>(null);
  /** The last celebration's country, for the map's burst: a new object each time, so the map knows it's new. */
  let mapBurst = $state<{ dxcc: number; big: boolean } | null>(null);

  /** Whether `r` is a first with its country, its country on a band, or on a mode (Phone, CW, Data), against `before`. */
  function celebrate(before: QsoRow[], r: QsoRow) {
    if (!view?.contest.general || r.dxcc == null || r.qtc) return;
    const cls = modeClass(r.mode);
    let country = true;
    let band = true;
    let mode = true;
    for (const q of before) {
      if (q.dxcc !== r.dxcc) continue;
      country = false;
      if (q.band === r.band) band = false;
      if (modeClass(q.mode) === cls) mode = false;
      if (!band && !mode) return;
    }
    const kind = country ? "country" : band ? "band" : "mode";
    const total = logIndex(before).dxcc.size + (country ? 1 : 0);
    celebration = {
      kind,
      call: r.call,
      country: r.country ?? `DXCC ${r.dxcc}`,
      dxcc: r.dxcc,
      band: r.band,
      modeName: { PH: "Phone", CW: "CW", DG: "Data" }[cls],
      total,
      milestone: country && MILESTONES.includes(total) ? total : null,
    };
    mapBurst = { dxcc: r.dxcc, big: country };
  }

  /** A multi-operator log's operators, from its setup: who's at the radio is picked from them at the entry line. None on
   * a joined log, where who you are is the callsign you joined with. */
  let operators = $derived(
    view && !joined ? [...new Set(view.setup.station.operators.toUpperCase().split(/[\s,;]+/).filter(Boolean))] : [],
  );
  /** Who's at the radio: logged with each contact. Kept for each log on this computer. */
  let operator = $state("");
  const OPERATOR_KEY = "qsoxchange.operator";
  let operatorLog = $derived(view ? `${view.setup.contest_id}|${view.setup.start}|${view.setup.station.callsign}` : "");
  $effect(() => {
    const log = operatorLog;
    try {
      const kept = JSON.parse(localStorage.getItem(OPERATOR_KEY) ?? "{}") as Record<string, string>;
      operator = kept[log] ?? "";
    } catch {
      operator = "";
    }
  });
  $effect(() => {
    const log = operatorLog;
    const op = operator;
    if (!log) return;
    try {
      const kept = JSON.parse(localStorage.getItem(OPERATOR_KEY) ?? "{}") as Record<string, string>;
      if ((kept[log] ?? "") === op) return;
      if (op) kept[log] = op;
      else delete kept[log];
      localStorage.setItem(OPERATOR_KEY, JSON.stringify(kept));
    } catch {
      // Not kept: picked again next time.
    }
  });

  async function logQso(input: QsoInput) {
    const before = view?.qsos ?? [];
    // The field view's OP/VK2ABC first; else who's picked at the entry line, in a multi-operator log.
    const logged = await api.logQso({ ...input, operator: input.operator || (operators.includes(operator) ? operator : "") });
    if (logged.kind === "view") {
      setView(logged.view);
    } else if (view) {
      // Only what changed comes back: the new contact (and, in a contest, what its scoring touched).
      const change: Changed =
        logged.kind === "delta"
          ? { kind: "rows", rows: logged.rows, removed: null, score: logged.score }
          : { kind: "rows", rows: [logged.row], removed: null };
      setView(applyChange(view, change), change);
      if (logged.kind === "row") celebrate(before, logged.row);
    }
  }

  /** A contact WSJT-X (or JTDX) logged: log it here too, as if it had been typed in. One at a time: the same contact can
   * arrive twice at once (its UDP message and its ADIF broadcast), and the second must find the first already in the log. */
  let wsjtxQueue: Promise<void> = Promise.resolve();
  function logWsjtx(q: WsjtxQso): Promise<void> {
    // A failure is said, and the queue goes on: one contact that couldn't be logged doesn't stop the next.
    wsjtxQueue = wsjtxQueue.then(() => logWsjtxNow(q)).catch((e) => say(`Couldn't log a contact from ${q.program || "WSJT-X"}: ${errorText(e)}`, true));
    return wsjtxQueue;
  }
  async function logWsjtxNow(q: WsjtxQso) {
    const from = q.program || "WSJT-X";
    if (!view) {
      say(`${from} logged ${q.call}, but no log is open to log it in`, true);
      return;
    }
    const mode = view.contest.general ? q.mode : q.contest_mode;
    if (!view.contest.bands.includes(q.band) || !view.contest.modes.includes(mode)) {
      say(`${from} logged ${q.call} on ${q.band} ${q.mode}, which this log doesn't take`, true);
      return;
    }
    // Already in the log (the same station, band and mode within two minutes): sent twice, or logged by hand.
    const at = new Date(q.time).getTime();
    const already = view.qsos.some(
      (r) => r.call === q.call && r.band === q.band && r.mode === mode && Math.abs(new Date(r.time).getTime() - at) < 120_000,
    );
    if (already) return;
    try {
      await logQso({
        time: q.time,
        call: q.call,
        band: q.band,
        mode,
        freq_khz: q.freq_khz,
        sent_rst: q.sent_rst,
        rcvd_rst: q.rcvd_rst,
        rcvd_nr: q.rcvd_nr,
        sent_exch: q.sent_exch,
        rcvd_exch: q.rcvd_exch,
        rcvd_locator: q.locator,
        name: q.name,
        qth: "",
        comment: q.comment,
      });
      say(`Logged ${q.call} from ${from}`);
    } catch (e) {
      say(`${from} logged ${q.call}, but it couldn't be logged here: ${errorText(e)}`, true);
    }
  }

  async function saveQso(qso: Qso, was: Qso, places?: PlaceEdit, country?: number) {
    try {
      const change = await api.updateQso(qso, was, places, country);
      if (view) setView(applyChange(view, change), change);
      editRow = null;
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** A QSL card asked for, or not: ADIF's "requested" (QSL_RCVD R), from Show missing. It leaves the list once confirmed. */
  async function markQslRequested(row: QsoRow, requested: boolean) {
    const was = qsoOf(row);
    try {
      const change = await api.updateQso({ ...was, qsl_rcvd: requested ? "R" : "" }, was);
      if (view) setView(applyChange(view, change), change);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function deleteQso(id: number) {
    try {
      const change = await api.deleteQso(id);
      if (view) setView(applyChange(view, change), change);
      editRow = null;
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The host has said yes: take its log. */
  async function joinedShared() {
    joinDialog = false;
    try {
      const v = await api.getLog();
      if (!v) {
        leaveRemote();
        say("The host has no log open to join", true);
        return;
      }
      setView(v);
      say(`Joined ${remote.hostCall}'s log as ${remote.you}`);
      refocus();
    } catch (e) {
      leaveRemote();
      say(errorText(e), true);
    }
  }

  function leaveShared() {
    leaveRemote();
    view = null;
    say("Left the shared log");
  }

  /** Delete a selection of contacts at once. */
  async function deleteQsos(ids: number[]) {
    try {
      const change = await api.deleteQsos(ids);
      if (view) setView(applyChange(view, change), change);
      editRow = null;
      say(`Deleted ${ids.length} contacts`);
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** An upload from the log under way, or how it went: shown along the top of the log. */
  let upload = $state<{ text: string; state: "busy" | "ok" | "bad"; done?: number; total?: number } | null>(null);
  let uploadTimer: ReturnType<typeof setTimeout> | undefined;

  /** Send contacts chosen in the log to an online log, with this computer's settings for it. */
  async function uploadRows(rows: QsoRow[], to: "qrz" | "clublog" | "lotw" | "eqsl") {
    if (!settings || !rows.length) return;
    if (upload?.state === "busy") {
      say("An upload is already under way: wait for it to finish", true);
      return;
    }
    const ids = rows.map((r) => r.id);
    const what = rows.length === 1 ? rows[0].call : `${rows.length} contacts`;
    const name = { qrz: "the QRZ Logbook", clublog: "Club Log", lotw: "LoTW", eqsl: "eQSL" }[to];
    clearTimeout(uploadTimer);
    upload = {
      text: to === "lotw" ? `Signing ${what} with TQSL and sending them to LoTW…` : `Sending ${what} to ${name}…`,
      state: "busy",
      ...(to === "qrz" ? { done: 0, total: Math.min(ids.length, 500) } : {}),
    };
    const unlisten = to === "qrz" ? await listen<[number, number]>(UPLOAD_PROGRESS_EVENT, (e) => {
      if (upload?.state === "busy") upload = { ...upload, done: e.payload[0], total: e.payload[1] };
    }) : null;
    try {
      let r: { message: string; view: LogView };
      if (to === "qrz") {
        if (!settings.qrz.logbook_key.trim()) throw new Error("Add your QRZ Logbook API key in Settings › QRZ.com first");
        r = await api.qrzUpload(settings.qrz.logbook_key, ids);
      } else if (to === "clublog") {
        const config = { ...settings.clublog, callsign: settings.clublog.callsign.trim() || myCall() };
        if (!config.token.trim()) throw new Error("Add your Club Log API token in Settings › Club Log first");
        r = await api.clublogUpload(config, false, ids);
      } else if (to === "eqsl") {
        if (!settings.eqsl.username.trim() || !settings.eqsl.password) throw new Error("Add your eQSL username and password in Settings › eQSL first");
        r = await api.eqslUpload(settings.eqsl, ids);
      } else {
        if (!settings.lotw.station_location.trim()) throw new Error("Choose your TQSL Station Location in Settings › LoTW first");
        r = await api.lotwUpload(settings.lotw, ids);
      }
      setView(r.view);
      upload = { text: r.message, state: "ok" };
      uploadTimer = setTimeout(() => (upload = null), 12_000);
    } catch (e) {
      upload = { text: `${name}: ${errorText(e)}`, state: "bad" };
    } finally {
      unlisten?.();
    }
  }

  /** The log's Fetch confirmations: LoTW, Club Log, the QRZ Logbook and eQSL in turn, each set up in Settings. */
  let fetchSteps = $state<FetchStep[] | null>(null);
  let fetchTimer: ReturnType<typeof setTimeout> | undefined;

  function fetchedText(s: MergeSummary): string {
    const parts = s.updated || !s.eqsl ? [s.updated ? `${s.updated.toLocaleString()} newly confirmed` : `none newly confirmed`] : [];
    if (s.eqsl) parts.push(`${s.eqsl.toLocaleString()} newly confirmed by eQSL${s.eqsl_ag ? ` (${s.eqsl_ag.toLocaleString()} AG)` : ""}`);
    if (s.already) parts.push(`${s.already.toLocaleString()} already confirmed`);
    if (s.unmatched) parts.push(`${s.unmatched.toLocaleString()} not in this log`);
    if (s.on_clublog) parts.push(`${s.on_clublog.toLocaleString()} marked as on Club Log`);
    if (s.on_qrz) parts.push(`${s.on_qrz.toLocaleString()} marked as in the QRZ Logbook`);
    if (s.skipped) parts.push(`${s.skipped} Club Log couldn't send (a fault on its side), left out`);
    if (s.note) parts.push(s.note);
    const since = s.since ? ` since ${s.since}` : "";
    return `${s.confirmed.toLocaleString()} confirmations${since}: ${parts.join(", ")}`;
  }

  /** `auto`: the fetch made by itself, when a log opens and every six hours; it says nothing if nothing is set up. */
  async function fetchConfirmations(auto = false) {
    if (!settings || !view || fetchSteps?.some((s) => s.state === "wait" || s.state === "busy")) return;
    const cfg = settings;
    const log = view.path;
    const clublog = { ...cfg.clublog, callsign: cfg.clublog.callsign.trim() || myCall() };
    const plan: { source: FetchStep["source"]; name: string; missing: string; run: () => Promise<{ summary: MergeSummary; view: LogView }> }[] = [
      {
        source: "lotw",
        name: "LoTW",
        missing: cfg.lotw.password ? "" : "Not set up: add your LoTW password in Settings › LoTW",
        run: () => api.lotwSync(cfg.lotw),
      },
      {
        source: "clublog",
        name: "Club Log",
        missing: clublog.token.trim() ? "" : "Not set up: add your Club Log API token in Settings › Club Log",
        run: () => api.clublogSync(clublog),
      },
      {
        source: "qrz",
        name: "QRZ",
        missing: cfg.qrz.logbook_key.trim() ? "" : "Not set up: add your QRZ Logbook API key in Settings › QRZ.com",
        run: () => api.qrzSync(cfg.qrz.logbook_key),
      },
      {
        source: "eqsl",
        name: "eQSL",
        missing: cfg.eqsl.username.trim() && cfg.eqsl.password ? "" : "Not set up: add your eQSL username and password in Settings › eQSL",
        run: () => api.eqslSync(cfg.eqsl),
      },
    ];
    if (auto && plan.every((p) => p.missing)) return;
    clearTimeout(fetchTimer);
    fetchSteps = plan.map((p) => ({
      source: p.source,
      name: p.name,
      state: p.missing ? "skip" : "wait",
      text: p.missing || "Waiting…",
    }));
    const set = (i: number, step: Partial<FetchStep>) => {
      if (fetchSteps) fetchSteps[i] = { ...fetchSteps[i], ...step };
    };
    // Each service says what it's doing (signing in, how much has come, matching) as it goes.
    const unlisten = await listen<[FetchStep["source"], string]>(CONFIRM_PROGRESS_EVENT, (e) => {
      const i = fetchSteps?.findIndex((s) => s.source === e.payload[0] && s.state === "busy") ?? -1;
      if (i >= 0) set(i, { text: e.payload[1] });
    });
    let failed = false;
    try {
      for (const [i, p] of plan.entries()) {
        if (p.missing) continue;
        set(i, { state: "busy", text: `Connecting to ${p.name}…`, started: Date.now() });
        try {
          const r = await p.run();
          setView(r.view);
          set(i, { state: "ok", text: fetchedText(r.summary), ended: Date.now() });
        } catch (e) {
          failed = true;
          set(i, { state: "bad", text: errorText(e), ended: Date.now() });
        }
      }
    } finally {
      unlisten();
    }
    noteFetched(log);
    // A clean run tidies itself away after a while; a failure stays until it's dismissed (one made by itself, for a
    // couple of minutes: it'll try again).
    if (!failed) fetchTimer = setTimeout(() => (fetchSteps = null), 30_000);
    else if (auto) fetchTimer = setTimeout(() => (fetchSteps = null), 120_000);
  }

  // Fetching by itself (Settings › Confirmations): soon after a general log opens, unless that log was fetched into in
  // the last half hour, then every six hours while it's open. Not into another computer's log, nor into a park or
  // summit activation's, which is usually out of reach of the internet (Fetch confirmations still works when asked).
  let fieldLog = $derived(view?.contest.number_rules === "pota" || view?.contest.number_rules === "sota");
  let autoLog = $derived(view && view.contest.general && !fieldLog && !joined && autoFetch.on ? view.path : null);
  $effect(() => {
    const log = autoLog;
    if (!log) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const arm = (ms: number) => {
      clearTimeout(timer);
      timer = setTimeout(run, Math.max(0, ms));
    };
    const run = () => {
      if (autoLog !== log) return;
      fetchConfirmations(true).finally(() => arm(AUTO_FETCH_EVERY_MS));
    };
    const since = Date.now() - lastFetched(log);
    arm(since >= AUTO_FETCH_GAP_MS ? 20_000 : AUTO_FETCH_EVERY_MS - since);
    return () => clearTimeout(timer);
  });

  async function showCabrillo() {
    try {
      const [text, findings] = await Promise.all([api.cabrilloText(), api.cabrilloCheck()]);
      cabrilloFindings = findings;
      cabrillo = text;
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function saveCabrillo() {
    if (!view) return;
    if (isMobile) {
      try {
        const where = await saveOnPhone(exportName("log"), "application/octet-stream", (p) => api.exportCabrillo(p));
        if (!where) return say("Cabrillo log not saved");
        cabrillo = null;
        say(`Saved Cabrillo log to ${where}`);
      } catch (e) {
        say(errorText(e), true);
      }
      return;
    }
    const path = await save({
      title: "Save Cabrillo log",
      defaultPath: exportName("log"),
      filters: [{ name: "Cabrillo log", extensions: ["log", "cbr", "txt"] }],
    });
    if (!path) return;
    try {
      await api.exportCabrillo(path);
      cabrillo = null;
      say(`Saved Cabrillo log to ${path}`);
      refocus();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The file name for exports: the callsign, and the contest for contest logs. */
  function exportName(ext: string) {
    if (!view) return "";
    const call = view.setup.station.callsign.replace(/\//g, "_");
    return general ? `${call}-log.${ext}` : `${call}-${view.contest.id}.${ext}`;
  }

  async function exportAdif(r: DateRange): Promise<boolean> {
    // A phone: Android's Save as window, written through it (a computer's save window there can't be written to, #75;
    // Downloads without asking looked like nothing happened, #81). Closed without saving: the export window stays.
    if (isMobile) {
      let n = 0;
      const where = await saveOnPhone(exportName("adi"), "application/octet-stream", async (p) => (n = await api.exportAdif(p, dayBound(r.from), dayBound(r.to, true))));
      if (!where) return false;
      say(`Exported ${n.toLocaleString()} contacts to ${where}`);
      return true;
    }
    const path = await save({
      title: "Export ADIF",
      defaultPath: exportName("adi"),
      filters: [{ name: "ADIF", extensions: ["adi"] }],
    });
    if (!path) return false;
    const n = await api.exportAdif(withExt(path, "adi"), dayBound(r.from), dayBound(r.to, true));
    say(`Exported ${n.toLocaleString()} contacts to ${withExt(path, "adi")}`);
    return true;
  }

  async function chooseAdifImport() {
    const file = await open({
      title: "Import ADIF",
      filters: [{ name: "ADIF", extensions: ["adi", "adif", "ADI", "txt"] }],
      multiple: false,
      directory: false,
    });
    // A phone's open window gives a content:// address: copied in first, so it can be read.
    if (file) {
      try {
        adifDialog = { kind: "import", file: isMobile ? await readable(file) : file };
      } catch (e) {
        say(errorText(e), true);
      }
    }
  }

  // Whether this computer is paired as a field logger, or has field loggers paired with it: read again when the
  // database changes and when Settings (where pairing is done) closes.
  $effect(() => {
    if (!database?.path || setupDialog) return;
    api.deviceStatus().then((s) => (devices = s)).catch(() => (devices = null));
  });

  /** On a field logger: send the open log to the main logger, over the network. */
  async function sendToMainLogger() {
    say("Sending to the main logger…");
    try {
      const r = await api.handoffSend();
      const n = r.added === 1 ? "1 new contact" : `${r.added.toLocaleString()} new contacts`;
      say(r.added ? `Sent ${n} to the main logger` : "Nothing new to send: the main logger has them all");
      sent = r;
    } catch (e) {
      say(errorText(e), true);
      sendFailed = errorText(e);
    }
  }

  function answerPairing(id: number, accept: boolean) {
    pairAsks = pairAsks.filter((a) => a.id !== id);
    api.handoffPairAnswer(id, accept).catch(() => {});
    if (accept) say("Accepted: they're paired once the field logger accepts too");
  }

  /** On a field logger: the open log as a signed file for the main logger, for when there's no network. */
  async function sendToDesktop() {
    const safe = (view?.name ?? "log").replace(/[^\w-]+/g, "-").replace(/^-+|-+$/g, "") || "log";
    // A phone has no folders to save in: the file goes to the share sheet (email, Drive, Nearby Share) instead.
    if (isMobile) {
      try {
        const path = await api.sharePath(`${safe}-handoff.adi`);
        const n = await api.handoffWrite(path);
        await api.shareFiles([path], `QSOXchange hand-off: ${view?.name ?? "log"}`);
        say(`${n === 1 ? "1 contact" : `${n.toLocaleString()} contacts`} ready to send: open the file on the main logger with Log › Take a hand-off file…`);
      } catch (e) {
        say(errorText(e), true);
      }
      return;
    }
    const path = await save({
      title: "Save a hand-off file for your main logger",
      defaultPath: `${safe}-handoff.adi`,
      filters: [{ name: "ADIF hand-off", extensions: ["adi"] }],
    });
    if (!path) return;
    try {
      const n = await api.handoffWrite(withExt(path, "adi"));
      say(`Saved ${n === 1 ? "1 contact" : `${n.toLocaleString()} contacts`}: open the file on the main logger with Log › Take a hand-off file…`);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** On a field logger: the open log's contacts for another field logger in the field (#47), so it counts them for
   * the activation and its dupes: by the share sheet on a phone (Nearby Share, Bluetooth), a file on a computer. */
  async function shareWithField() {
    const safe = (view?.name ?? "log").replace(/[^\w-]+/g, "-").replace(/^-+|-+$/g, "") || "log";
    const name = `${safe}-shared.adi`;
    try {
      let n = 0;
      if (isMobile) {
        const path = await api.sharePath(name);
        n = await api.fieldShareWrite(path);
        await api.shareFiles([path], `QSOXchange contacts: ${view?.name ?? "log"}`);
      } else {
        const path = await save({ title: "Save your contacts for another field logger", defaultPath: name, filters: [{ name: "ADIF", extensions: ["adi"] }] });
        if (!path) return;
        n = await api.fieldShareWrite(withExt(path, "adi"));
      }
      say(`${n === 1 ? "1 contact" : `${n.toLocaleString()} contacts`} ready: on the other field logger, Log › Take another field logger's contacts…`);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** On a field logger: another field logger's contacts (#47), counted here for the activation and its dupes, and
   * left for that one to send home. Into the open log when it's that activation, else the log for it, or a new one. */
  async function takeFieldShare() {
    const file = await open({ title: "Another field logger's contacts", multiple: false, filters: [{ name: "ADIF", extensions: ["adi", "adif"] }] });
    if (typeof file !== "string") return;
    try {
      const path = await readable(file);
      const seen = await api.fieldShareInspect(path);
      const openId = view ? Number(view.path.split("#").pop()) : NaN;
      const into = seen.matches.find(([id]) => id === openId)?.[0] ?? seen.matches[0]?.[0] ?? null;
      const r = await api.fieldShareReceive(path, into);
      if (r.view) setView(r.view);
      const where = seen.matches.find(([id]) => id === r.log_id)?.[1] ?? seen.log_name;
      say(
        r.added
          ? `${r.added === 1 ? "1 contact" : `${r.added} contacts`} from ${seen.device_name} into “${where}”: counted here, and sent home from ${seen.device_name}${r.repeats ? ` (${r.repeats} here already)` : ""}`
          : `Nothing new from ${seen.device_name}: ${r.repeats} here already`,
      );
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** On the desktop: check a hand-off file a field logger sent, then say where its contacts go. */
  async function takeHandoff() {
    const path = await open({ title: "Open a hand-off file", multiple: false, filters: [{ name: "ADIF hand-off", extensions: ["adi", "adif"] }] });
    if (typeof path !== "string") return;
    try {
      handoff = { path, preview: await api.handoffInspect(path) };
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function importAdif(r: DateRange) {
    const result = await api.importAdif(adifDialog?.file ?? "", dayBound(r.from), dayBound(r.to, true));
    setView(result.view);
    say(`Imported ${result.summary.imported.toLocaleString()} contacts`);
    return result.summary;
  }

  /** The files POTA takes, one for each park and UTC day, into a folder chosen here. */
  async function exportPotaFiles() {
    // A phone has no folder to choose (its open window gives none that can be written to): the files go to the share
    // sheet, as the field view's Share log files does.
    if (isMobile) {
      try {
        const names = await api.shareLog();
        say(`Shared ${names.length === 1 ? names[0] : `${names.length} files: ${names.join(", ")}`}`);
      } catch (e) {
        say(errorText(e), true);
      }
      return;
    }
    const folder = await open({ title: "Where to put the park upload files", directory: true, multiple: false });
    if (typeof folder !== "string") return;
    try {
      const files = await api.exportPota(folder);
      const list = files.map((f) => {
        const needed = f.program === "WWFF" ? (f.park.startsWith("VKFF-") ? 10 : 44) : 10;
        return `${f.name} (${f.contacts}${f.contacts < needed ? `, ${needed - f.contacts} short of ${needed}` : ""})`;
      });
      const where = [files.some((f) => f.program === "POTA") && "pota.app", files.some((f) => f.program === "WWFF") && "the WWFF (VKFF) log manager"]
        .filter(Boolean)
        .join(" and ");
      say(`Wrote ${files.length === 1 ? "1 file" : `${files.length} files`} for ${where}: ${list.join(", ")}`);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The POTA parks' files, straight to pota.app (once POTA has approved it). */
  async function uploadPota() {
    say("Uploading to POTA…");
    try {
      const said = await api.potaUpload();
      say(said.join(" "), said.some((l) => l.startsWith("✗")));
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function exportScoreSheet() {
    if (!view) return;
    if (isMobile) {
      try {
        const where = await saveOnPhone(exportName("csv"), "text/csv", (p) => api.exportScoreSheet(p));
        say(where ? `Exported score sheet to ${where}` : "Score sheet not saved");
      } catch (e) {
        say(errorText(e), true);
      }
      return;
    }
    const path = await save({
      title: "Export score sheet",
      defaultPath: exportName("csv"),
      filters: [{ name: "CSV spreadsheet", extensions: ["csv"] }],
    });
    if (!path) return;
    try {
      await api.exportScoreSheet(withExt(path, "csv"));
      say(`Exported score sheet to ${withExt(path, "csv")}`);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** Save the Setup dialog: the lookup settings, then the log's setup. */
  async function saveSetupDialog(setup: LogSetup | null, lookups: Lookups | null, name: string) {
    if (lookups && settings) {
      try {
        settings.qrz = lookups.qrz;
        settings.cluster = lookups.cluster;
        settings.clublog = lookups.clublog;
        settings.chat = lookups.chat;
        settings.wsjtx = lookups.wsjtx;
        settings.backup = lookups.backup;
        settings.pnp = lookups.pnp;
        settings.pota = lookups.pota;
        settings.protect = lookups.protect;
        settings.lotw = lookups.lotw;
        settings.eqsl = lookups.eqsl;
        // The Keyer tab's changes, kept with the rest; dropped only once they're saved, so a failed save can be tried again.
        if (keyerDraft) settings.keyer = keyerDraft;
        // The Radio tab's changes: connected (which keeps them) by the same Save.
        if (rigDraft) {
          await api.rigConnect(rigDraft);
          settings.rig = rigDraft;
        }
        await api.saveSettings($state.snapshot(settings) as Settings);
        keyerDraft = null;
        rigDraft = null;
        clusterStatus = await api.clusterConnect(lookups.cluster);
        heardStatus = await api.heardStatus();
      } catch (e) {
        say(errorText(e), true);
        return;
      }
    }
    if (setup) return saveSetup(setup, name);
    setupDialog = null;
    refocus();
  }

  /** The Keyer tab's changes while Settings is open: its Save keeps them, Cancel drops them. */
  let keyerDraft: KeyerConfig | null = null;
  /** The Radio tab's changes while Settings is open, not yet connected: its Save connects them, Cancel drops them. */
  let rigDraft: Settings["rig"] | null = null;

  /** Save the voice keyer settings: from its dialog, a new recording or the repeat time. */
  async function saveKeyer(keyer: KeyerConfig) {
    if (!settings) return;
    try {
      settings.keyer = keyer;
      await api.saveSettings($state.snapshot(settings) as Settings);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** The setup guide is done or skipped: keep what was filled in, and use it now. */
  async function finishWelcome(next: Settings) {
    welcomeWizard = false;
    try {
      settings = next;
      await api.saveSettings($state.snapshot(next) as Settings);
      clusterStatus = await api.clusterConnect(next.cluster);
      heardStatus = await api.heardStatus();
      if (next.station.callsign) say(`Welcome, ${next.station.callsign}!`);
    } catch (e) {
      say(errorText(e), true);
    }
    refocus();
  }

  /** Whether the last database opens at startup. Unless chosen, not on macOS: it asks before an
   *  app touches Documents, so there that happens when you choose, on the start screen. */
  function opensDatabaseAtStart() {
    return settings?.open_database ?? !navigator.userAgent.includes("Mac");
  }

  async function saveOpenDatabase(on: boolean) {
    if (!settings) return;
    try {
      settings.open_database = on;
      await api.saveSettings($state.snapshot(settings) as Settings);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function saveCheckUpdates(on: boolean) {
    if (!settings) return;
    try {
      settings.check_updates = on;
      await api.saveSettings($state.snapshot(settings) as Settings);
    } catch (e) {
      say(errorText(e), true);
    }
  }

  async function connectRotator(config: Settings["rotator"]) {
    try {
      await api.rotatorConnect(config);
      if (settings) settings.rotator = config;
      say("Rotator connected");
    } catch (e) {
      say(errorText(e), true);
    }
  }

  /** Connect the antenna controller; the window stays open to show it connecting. */
  async function connectAntenna(config: Settings["antenna"]) {
    try {
      await api.antennaConnect(config);
      if (settings) settings.antenna = config;
    } catch (e) {
      say(errorText(e), true);
    }
  }

  // The rotator's heading, everywhere; and where headings are worked out from, before a log is open.
  watchRotator();
  $effect(() => {
    const home = view?.setup.station.locator || settings?.station.locator || "";
    if (home) rotator.home = home;
  });

  async function connectRig(config: Settings["rig"]) {
    try {
      await api.rigConnect(config);
      if (settings) settings.rig = config;
      rigDraft = null;
      // From the setup guide's own window: closed. From Settings: it stays open, on the Radio tab.
      if (rigDialog) {
        rigDialog = false;
        refocus();
      } else say("Radio connected");
    } catch (e) {
      say(errorText(e), true);
    }
  }
  /** Ctrl+Z opens the QTC window in a contest with QTCs (WAE), as it does in N1MM+. */
  function onWindowKeydown(e: KeyboardEvent) {
    // Esc closes a title-bar menu first.
    if (menuOpen && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      menuOpen = null;
      return;
    }
    // The antenna, from the keyboard. As in N1MM+: Alt+J turns it to the call on the entry line by the
    // short path, Alt+L by the long path, and Ctrl+Alt+J stops it. Alt+T is short path, and again
    // toggles short and long; Shift+Alt+T goes straight to the long path. By the key's place (code), as
    // Option with a letter types a symbol on a Mac.
    const rotorKey =
      e.altKey && !e.metaKey && rotator.status.set_up && !document.querySelector("[role=dialog]")
        ? e.ctrlKey
          ? e.code === "KeyJ" && !e.shiftKey && "stop"
          : e.code === "KeyJ" && !e.shiftKey
            ? "short"
            : e.code === "KeyL" && !e.shiftKey
              ? "long"
              : e.code === "KeyT" && (e.shiftKey ? "long" : "toggle")
        : false;
    // Ctrl+↑ and Ctrl+↓ (⌘ on a Mac): the band spectrum's next needed station up or down the band.
    if (
      (e.ctrlKey || e.metaKey) &&
      !e.altKey &&
      !e.shiftKey &&
      (e.key === "ArrowUp" || e.key === "ArrowDown") &&
      spectrum &&
      !document.querySelector("[role=dialog]")
    ) {
      e.preventDefault();
      spectrum.stepNeeded(e.key === "ArrowUp" ? 1 : -1);
      return;
    }
    if (rotorKey) {
      e.preventDefault();
      if (rotorKey === "stop") {
        stopRotator().then((text) => say(text, rotator.error));
        return;
      }
      if (!typedCall.trim()) {
        say("Type a call to turn the antenna to it", true);
        return;
      }
      (rotorKey === "toggle"
        ? togglePath(typedCall, check?.known_locator)
        : turnToCall(typedCall, check?.known_locator, rotorKey === "long")
      ).then((text) => say(text, rotator.error));
      return;
    }
    // Alt+P spots the call on the entry line, as N1MM+'s Spot It does: the spot box, for a comment, then Enter.
    if (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && e.code === "KeyP" && view && !document.querySelector("[role=dialog]")) {
      e.preventDefault();
      if (!entry?.spotIt()) say("Type a call to spot it", true);
      return;
    }
    const hasQtc = (view?.contest.scoring.qtc_points ?? 0) > 0;
    if (hasQtc && e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && e.code === "KeyZ" && !qtcDialog && !document.querySelector("[role=dialog]")) {
      e.preventDefault();
      qtcDialog = true;
    }
  }

  // ---- The left column's blocks (spectrum, entry line, log): reordered by their grips. ----
  type LeftBlock = "spectrum" | "entry" | "log" | "cluster" | "strip";
  const LEFT_DEFAULT: LeftBlock[] = ["spectrum", "entry", "log", "strip"];
  const LEFT_KEY = "qsoxchange.left.order";
  function savedLeftOrder(): LeftBlock[] {
    try {
      const saved = JSON.parse(localStorage.getItem(LEFT_KEY) ?? "[]");
      const known = Array.isArray(saved) ? saved.filter((b): b is LeftBlock => [...LEFT_DEFAULT, "cluster"].includes(b)) : [];
      return [...new Set([...known, ...LEFT_DEFAULT])];
    } catch {
      return [...LEFT_DEFAULT];
    }
  }
  let leftOrder = $state<LeftBlock[]>(savedLeftOrder());

  /** The side panels' tiles in the middle, in a row under the log, in a contest log (Pace, Missing mults, the bands
   *  and the DX cluster, to start with): moved there and back by the buttons on each. Kept. */
  const MIDDLE_TILES_KEY = "qsoxchange.tiles.middleColumns";
  /** In columns, top to bottom: Pace above the bands, then Missing mults, the gauges, and the DX cluster. */
  const MIDDLE_DEFAULT = () => [["pace", "contestBands", "onoff", "qsovalue"], ["missing"], ["gauges"], ["cluster"]];
  let middleColumns = $state<string[][]>((() => {
    try {
      const saved = JSON.parse(localStorage.getItem(MIDDLE_TILES_KEY) ?? "null");
      if (!Array.isArray(saved)) return MIDDLE_DEFAULT();
      const cols: string[][] = saved.filter(Array.isArray).map((c: unknown[]) => c.filter((t): t is string => typeof t === "string")).filter((c) => c.length);
      // The gauges came after the row did: put once beside the DX cluster in a row already arranged.
      if (!localStorage.getItem("qsoxchange.tiles.gaugesPlaced")) {
        localStorage.setItem("qsoxchange.tiles.gaugesPlaced", "1");
        if (!cols.flat().includes("gauges")) {
          const at = cols.findIndex((c) => c.includes("cluster"));
          cols.splice(at < 0 ? cols.length : at, 0, ["gauges"]);
          localStorage.setItem(MIDDLE_TILES_KEY, JSON.stringify(cols));
        }
      }
      // On and off time came out of Contest info later: put once under By band, wherever that is.
      if (!localStorage.getItem("qsoxchange.tiles.onoffPlaced")) {
        localStorage.setItem("qsoxchange.tiles.onoffPlaced", "1");
        if (!cols.flat().includes("onoff")) {
          const col = cols.find((c) => c.includes("contestBands"));
          if (col) col.splice(col.indexOf("contestBands") + 1, 0, "onoff");
          else cols.unshift(["onoff"]);
          localStorage.setItem(MIDDLE_TILES_KEY, JSON.stringify(cols));
        }
      }
      // QSO value came later: put once under On and off time, or By band, wherever that is.
      if (!localStorage.getItem("qsoxchange.tiles.qsovaluePlaced")) {
        localStorage.setItem("qsoxchange.tiles.qsovaluePlaced", "1");
        if (!cols.flat().includes("qsovalue")) {
          const after = cols.flat().includes("onoff") ? "onoff" : "contestBands";
          const col = cols.find((c) => c.includes(after));
          if (col) col.splice(col.indexOf(after) + 1, 0, "qsovalue");
          else cols.unshift(["qsovalue"]);
          localStorage.setItem(MIDDLE_TILES_KEY, JSON.stringify(cols));
        }
      }
      return cols;
    } catch {
      return MIDDLE_DEFAULT();
    }
  })());
  /** Every tile in the middle. */
  let middleTiles = $derived(middleColumns.flat());
  /** Each tile's width in the row, where dragged; and the row's height, where dragged. Kept. */
  const MIDDLE_WIDTHS_KEY = "qsoxchange.tiles.middleWidths";
  const STRIP_HEIGHT_KEY = "qsoxchange.tiles.middleHeight";
  let middleWidths = $state<Record<string, number>>((() => {
    try {
      const w = JSON.parse(localStorage.getItem(MIDDLE_WIDTHS_KEY) ?? "{}");
      return w && typeof w === "object" ? w : {};
    } catch {
      return {};
    }
  })());
  let stripHeight = $state<number | null>((() => {
    try {
      const h = Number(localStorage.getItem(STRIP_HEIGHT_KEY));
      return h >= 100 ? h : null;
    } catch {
      return null;
    }
  })());
  function keep(key: string, value: unknown) {
    try {
      if (value == null) localStorage.removeItem(key);
      else localStorage.setItem(key, typeof value === "string" ? value : JSON.stringify(value));
    } catch {
      // Lasts until QSOXchange closes.
    }
  }
  const MIDDLE_HEIGHTS_KEY = "qsoxchange.tiles.middleHeights";
  let middleHeights = $state<Record<string, number>>((() => {
    try {
      const h = JSON.parse(localStorage.getItem(MIDDLE_HEIGHTS_KEY) ?? "{}");
      return h && typeof h === "object" ? h : {};
    } catch {
      return {};
    }
  })());
  function setTileHeight(id: string, height: number | null) {
    const next = { ...middleHeights };
    if (height == null) delete next[id];
    else next[id] = height;
    middleHeights = next;
    keep(MIDDLE_HEIGHTS_KEY, next);
  }
  function setTileWidth(id: string, width: number | null) {
    const next = { ...middleWidths };
    if (width == null) delete next[id];
    else next[id] = width;
    middleWidths = next;
    keep(MIDDLE_WIDTHS_KEY, next);
  }
  function orderMiddle(columns: string[][]) {
    middleColumns = columns;
    keep(MIDDLE_TILES_KEY, columns);
  }

  function moveTile(id: string, toMiddle: boolean) {
    // To the middle: a column of its own at the end. Back to the side: out of its column.
    const rest = middleColumns.map((c) => c.filter((t) => t !== id)).filter((c) => c.length);
    orderMiddle(toMiddle ? [...rest, [id]] : rest);
  }


  /** The DX cluster in the middle, beside the log and the same size, instead of in the side panels. Kept. */
  const CLUSTER_MIDDLE_KEY = "qsoxchange.cluster.middle";
  let clusterMiddle = $state((() => {
    try {
      return localStorage.getItem(CLUSTER_MIDDLE_KEY) === "1";
    } catch {
      return false;
    }
  })());
  /** The DX cluster's height in the middle, dragged by its edge next to the log; null shares the room equally. Kept. */
  const CLUSTER_HEIGHT_KEY = "qsoxchange.cluster.height";
  let clusterHeight = $state<number | null>((() => {
    try {
      const h = Number(localStorage.getItem(CLUSTER_HEIGHT_KEY));
      return h >= 120 ? h : null;
    } catch {
      return null;
    }
  })());
  // The row's limits, measured as its panels load and change: no shorter than shows what matters in the top panel of
  // each column, and no taller than its tallest column. Its height kept is drawn within them, and kept as chosen.
  let rowLimits = $state<{ min: number; max: number } | undefined>(undefined);
  $effect(() => {
    // Looked for again when the row comes and goes, or moves.
    void leftOrder;
    void middleColumns;
    if (!leftColumn || !view || stripHeight == null) return;
    const block = leftColumn.querySelector<HTMLElement>('[data-block="strip"]');
    if (!block) return;
    return watch(block, () => {
      const min = rowMin(block);
      const max = Math.max(min, rowMax(block));
      if (rowLimits?.min !== min || rowLimits?.max !== max) rowLimits = { min, max };
    });
  });
  /** A block's edge next to the log: the bottom when it's above the log, the top when below. */
  const aboveLog = (b: LeftBlock) => leftOrder.indexOf(b) < leftOrder.indexOf("log");
  /** Drag the DX cluster's or the row's edge next to the log: it gets taller or shorter, the log the rest. */
  function dragClusterHeight(e: PointerEvent, which: "cluster" | "strip" = "cluster") {
    if (e.button !== 0) return;
    e.preventDefault();
    const block = (e.currentTarget as HTMLElement).parentElement!;
    const startY = e.clientY;
    const startH = block.getBoundingClientRect().height;
    const col = leftColumn?.getBoundingClientRect().height ?? 800;
    const down = aboveLog(which) ? 1 : -1;
    // The row no shorter than shows what matters in the top panel of each column.
    const least = which === "strip" ? rowMin(block) : 120;
    // And no taller than its tallest column.
    const most = which === "strip" ? rowMax(block) : Infinity;
    const move = (ev: PointerEvent) => {
      const h = Math.round(Math.max(least, Math.min(col - 200, most, startH + (ev.clientY - startY) * down)));
      if (which === "strip") stripHeight = h;
      else clusterHeight = h;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (which === "strip") keep(STRIP_HEIGHT_KEY, stripHeight == null ? null : String(stripHeight));
      else keep(CLUSTER_HEIGHT_KEY, clusterHeight == null ? null : String(clusterHeight));
      refocus();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }
  function resetClusterHeight() {
    clusterHeight = null;
    try {
      localStorage.removeItem(CLUSTER_HEIGHT_KEY);
    } catch {
      // Nothing kept.
    }
  }

  function moveCluster() {
    clusterMiddle = !clusterMiddle;
    // Into the middle below the log, the first time; where it was dragged to, after that.
    if (clusterMiddle && !leftOrder.includes("cluster")) leftOrder = [...leftOrder, "cluster"];
    try {
      localStorage.setItem(CLUSTER_MIDDLE_KEY, clusterMiddle ? "1" : "0");
      localStorage.setItem(LEFT_KEY, JSON.stringify(leftOrder));
    } catch {
      // Not kept: it lasts until QSOXchange closes.
    }
    say(clusterMiddle ? "DX cluster in the middle, beside the log" : "DX cluster back in the side panels");
  }
  /** Changed to draw the side panel afresh, in its first order. */
  let tilesKey = $state(0);
  /** How many tiles the side column is showing: in Minimal, none means no column at all. */
  let sideShown = $state(1);
  /** Whether the Park spots tile is showing, in the side column or the row under the log: a typed call is looked up
   * in the park spots only then. */
  let parkSpotsSide = $state(false);
  let parkSpotsMiddle = $state(false);
  let noSide = $derived(viewMode.mode === "minimal" && sideShown === 0);
  let currentView = $derived(VIEW_MODES.find((m) => m.id === viewMode.mode)!);

  // In a contest log, the log on the left and the panels under it (Pace, Missing mults, the gauges, the DX cluster)
  // on the right, side by side under the entry line, rather than a short wide log over a long row of panels. Where
  // the window's wide enough for both; otherwise one above the other, as before. The log's share of the width is
  // dragged, and kept, as is whether they're side by side (View menu).
  const BESIDE_KEY = "qsoxchange.layout.logBeside";
  const SHARE_KEY = "qsoxchange.layout.logShare";
  const LOG_SHARE_DEFAULT = 42;
  let logBeside = $state((() => {
    try {
      return localStorage.getItem(BESIDE_KEY) !== "0";
    } catch {
      return true;
    }
  })());
  let logShare = $state((() => {
    try {
      const n = Number(localStorage.getItem(SHARE_KEY));
      return n >= 20 && n <= 80 ? n : LOG_SHARE_DEFAULT;
    } catch {
      return LOG_SHARE_DEFAULT;
    }
  })());
  /** The middle column's width, for whether there's room for the log and the panels side by side. */
  let leftWidth = $state(0);
  $effect(() => {
    const col = leftColumn;
    if (!col) return;
    const ro = new ResizeObserver(() => (leftWidth = col.clientWidth));
    ro.observe(col);
    return () => ro.disconnect();
  });
  const PAIR_MIN = 1100;
  let pairOn = $derived(!!view && !view.contest.general && middleTiles.length > 0 && logBeside && leftWidth >= PAIR_MIN);
  function toggleBeside() {
    logBeside = !logBeside;
    keep(BESIDE_KEY, logBeside ? "1" : "0");
    say(logBeside ? "The log beside the panels" : "The panels under the log");
  }
  let pairEl = $state<HTMLElement>();
  /** Drag the edge between the log and the panels: the log's share of the width. */
  function dragShare(e: PointerEvent) {
    if (e.button !== 0 || !pairEl) return;
    e.preventDefault();
    const box = pairEl.getBoundingClientRect();
    const edge = e.currentTarget as HTMLElement;
    edge.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => (logShare = Math.round(Math.max(20, Math.min(80, ((m.clientX - box.left) / box.width) * 100))));
    const up = () => {
      edge.removeEventListener("pointermove", move);
      edge.removeEventListener("pointerup", up);
      keep(SHARE_KEY, String(logShare));
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("pointerup", up);
  }

  /** Both columns back in their first order, the side panel its first width, and this view's panels its preset. */
  function resetLayout() {
    try {
      for (const key of [LEFT_KEY, TILE_ORDER_KEY, hiddenKey(viewMode.mode), SIDE_KEY]) localStorage.removeItem(key);
    } catch {
      // Nothing kept to forget.
    }
    leftOrder = [...LEFT_DEFAULT];
    clusterMiddle = false;
    clusterHeight = null;
    middleColumns = MIDDLE_DEFAULT();
    middleWidths = {};
    middleHeights = {};
    stripHeight = null;
    logShare = LOG_SHARE_DEFAULT;
    keep(SHARE_KEY, null);
    try {
      localStorage.removeItem(MIDDLE_TILES_KEY);
      localStorage.removeItem(MIDDLE_WIDTHS_KEY);
      localStorage.removeItem(MIDDLE_HEIGHTS_KEY);
      localStorage.removeItem(STRIP_HEIGHT_KEY);
      localStorage.removeItem(CLUSTER_MIDDLE_KEY);
      localStorage.removeItem(CLUSTER_HEIGHT_KEY);
    } catch {
      // Nothing kept.
    }
    sideWidth = SIDE_MIN;
    tilesKey++;
    say(`Panels back where they started (the ${currentView.name} view)`);
  }
  /** The radio's frequency as the entry line follows it, for the spectrum. */
  let entryFreq = $state<number | null>(null);
  let leftColumn = $state<HTMLElement>();
  let leftDragging = $state<LeftBlock | null>(null);
  let leftDropAt = $state(0);
  let leftDropY = $state(0);

  /** Drag a left-column block by its grip; a line shows where it will go. */
  function grabLeft(e: PointerEvent, id: LeftBlock) {
    if (e.button !== 0 || !leftColumn) return;
    e.preventDefault();
    const col = leftColumn;
    const startY = e.clientY;
    let moved = false;
    const shown = () => leftOrder.filter((b) => col.querySelector(`[data-block="${b}"]`));
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - startY) < 5) return;
      moved = true;
      leftDragging = id;
      const ids = shown();
      const rects = ids.map((b) => col.querySelector(`[data-block="${b}"]`)!.getBoundingClientRect());
      let at = rects.findIndex((r) => ev.clientY < r.top + r.height / 2);
      if (at < 0) at = rects.length;
      leftDropAt = at;
      const top = col.getBoundingClientRect().top;
      leftDropY = (at < rects.length ? rects[at].top - 6 : rects[rects.length - 1].bottom + 6) - top;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (moved) {
        const ids = shown();
        const before = ids[leftDropAt];
        if (before !== id) {
          const rest = leftOrder.filter((b) => b !== id);
          const last = ids.filter((b) => b !== id).at(-1);
          const i = before ? rest.indexOf(before) : last ? rest.indexOf(last) + 1 : rest.length;
          rest.splice(i, 0, id);
          leftOrder = rest;
          try {
            localStorage.setItem(LEFT_KEY, JSON.stringify(leftOrder));
          } catch {
            // Not kept: the order lasts until QSOXchange closes.
          }
        }
      }
      leftDragging = null;
      refocus();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }


</script>

{#snippet logTable()}
  {#if view}
    <LogTable
      rows={view.qsos}
      contest={view.contest}
      highlight={check?.previous[0]?.call ?? ""}
      callFilter={typedCall}
      bind:range
      hostCall={joined ? remote.hostCall : sharedOperators.length ? settings?.station.callsign.trim().toUpperCase() || "HOST" : ""}
      multiOp={(view.setup.categories["CATEGORY-OPERATOR"] ?? "").toUpperCase().startsWith("MULTI")}
      ownCall={view.setup.station.callsign.trim().toUpperCase()}
      onedit={(r) => (editRow = r)}
      ondelete={(r) => deleteQso(r.id)}
      ondeleteMany={(rs) => deleteQsos(rs.map((r) => r.id))}
      onspot={spotFromLog}
      onupload={joined ? undefined : uploadRows}
      uploadStatus={upload}
      onuploadclose={() => (upload = null)}
      onfetch={joined || !view.contest.general ? undefined : () => fetchConfirmations()}
      {fetchSteps}
      onfetchclose={() => {
        clearTimeout(fetchTimer);
        fetchSteps = null;
      }}
      ondone={refocus}
    />
  {/if}
{/snippet}

{#snippet scorePanel(strip: boolean, beside = false)}
  {#if view}
        <ScorePanel
          {strip}
          {beside}
          onparkspots={(on) => (strip ? (parkSpotsMiddle = on) : (parkSpotsSide = on))}
          middle={view.contest.general ? [] : middleTiles}
          onmiddle={moveTile}
          onmiddleorder={orderMiddle}
          columns={middleColumns}
          widths={middleWidths}
          onwidth={setTileWidth}
          heights={middleHeights}
          onheight={setTileHeight}
          {view}
          {check}
          rows={rangeRows}
          {range}
          spots={visibleSpots}
          {clusterStatus}
          clusterInMiddle={clusterMiddle}
          onclustermove={moveCluster}
          hidden={popped}
          onpopout={joined ? undefined : popOut}
          band={entryBand}
          onband={goToBand}
          chat={settings?.chat ?? null}
          place={check?.place ?? null}
          onlookup={(s) => (lookupSpot = s)}
          onsettings={() => openSettings("cluster")}
          onclusterlogin={useClusterLogin}
          onspotbox={openSpotBox}
          alertSpotted={settings?.cluster.alert_spotted ?? true}
          {ownSpots}
          {heard}
          {heardStatus}
          stationCall={myCall()}
          oncall={(c) => entry?.useSpot(c, null)}
          onspot={(s) => entry?.workSpot(s)}
          onaward={(missing) => {
            awardMissing = !!missing;
            awardOpen = true;
          }}
          ontimelapse={() => (timelapseOpen = true)}
          onyear={() => (yearOpen = true)}
          burst={mapBurst}
          onopenings={() => (openingsOpen = true)}
          entryCall={typedCall}
          onrotator={() => openSettings("rotator")}
          onparkspot={(s) =>
            entry?.workSpot(
              {
                time: s.time,
                freq_khz: s.freq_khz,
                call: s.activator,
                spotter: s.spotter,
                comment: `${s.mode} ${s.comments}`.trim(),
                band: bandOfKhz(s.freq_khz),
              },
              s.reference,
              s.park_name,
            )}
          radioKhz={rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null}
          radioMode={rig.connected ? (rig.rig_mode ?? null) : null}
          onpark={joined ? undefined : moveTo}
          bind:shown={sideShown}
          {contests}
          onstartcontest={(c, start) => newLog(c, start)}
          collapsed={noSide}
        />
  {/if}
{/snippet}

<svelte:window onkeydown={onWindowKeydown} />

<div class="app">
  {#if !fieldView}
  <!-- The window has no frame: the header is its title bar, dragged by any part that isn't a control. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class:minimal={viewMode.mode === "minimal"} onmousedown={dragTitleBar} ondblclick={maximiseTitleBar}>
    <div class="title">
      <Brand />
      {#if version}<span class="version">v{version}</span>{/if}
      {#if view}
        <span class="contest" title="The log's name in your database: {view.name}">{view.name}</span>
        <span class="mono call" title="The log: {view.name}">{view.setup.station.callsign}</span>
      {/if}
    </div>
    <nav aria-label="Menu" bind:this={navEl}>
      <button class="menubtn" class:open={menuOpen === "log"} onclick={(e) => toggleMenu("log", e)} aria-haspopup="menu" aria-expanded={menuOpen === "log"} title="New, open, import, export and share logs"
        >Log{shareState ? ` · ${shareState}` : ""} ▾</button
      >
      <button data-tuck="settings" onclick={openSetup} disabled={!settings} title="Settings: the radio, rotator, antenna and keyer, log setup, online logbooks, DX cluster and more"
        >Settings…</button
      >
      <button data-tuck="awards" onclick={() => (awardsOpen = true)} disabled={!view || !general} title={view && !general ? "Awards are worked out from a general log" : "DXCC, WAZ, WAC, WPX and VUCC: how far along you are, and what to claim"}>Awards</button>
      <button data-tuck="mission" onclick={openMission} disabled={!view} title="Mission control: a full-screen dashboard (score, rate gauge, map, the latest contacts) in its own window, for a second screen or a projector">Mission control</button>
      <button data-tuck="views" class="menubtn" class:open={menuOpen === "view"} onclick={(e) => toggleMenu("view", e)} aria-haspopup="menu" aria-expanded={menuOpen === "view"} title="How much is on screen: Minimal, Standard or Advanced (now {currentView.name})">View ▾</button>
      <button data-tuck="about" onclick={() => (aboutDialog = true)} title="Version, updates, the setup guide and the diagnostics report">About</button>
      <button
        class="menubtn more"
        class:open={menuOpen === "more"}
        onclick={(e) => toggleMenu("more", e)}
        aria-haspopup="menu"
        aria-expanded={menuOpen === "more"}
        title="What doesn't fit in the title bar in a window this narrow">More ▾</button
      >
      {#if updates.installed && updates.available}
        <button class="update" onclick={restartNow} title="QSOXchange {updates.available.version} is installed: restart to start it"
          >Restart to update</button
        >
      {:else if updates.available}
        <button
          class="update"
          onclick={reviewUpdate}
          disabled={updates.installing}
          title="See what's new in QSOXchange {updates.available.version}, then install it"
          >{updates.installing
            ? `Updating${updates.progress != null ? ` ${Math.round(updates.progress * 100)}%` : "…"}`
            : `Update to ${updates.available.version}`}</button
        >
      {/if}
      <!-- The strip's free room: pushes the readouts to the right (the whole title bar drags the window). -->
      <div class="navspace"></div>
      {#if showNotice || (notice && !dxTick)}
        <span class="notice" class:error={noticeIsError} title={notice}>{notice}</span>
      {:else if dxTick}
        {#key dxTick.spot.call}
          <button
            data-tuck="ticker"
            class="notice ticker"
            class:need={!!dxTick.need}
            onclick={() => dxTick && entry?.workSpot(dxTick.spot)}
            title="DXpedition spotted by {dxTick.spot.spotter}{dxTick.spot.comment ? `: ${dxTick.spot.comment}` : ''}. Click to work it."
          >
            <span class="label">DXpedition{dxTicker.length > 1 ? ` ${(tickerIndex % dxTicker.length) + 1}/${dxTicker.length}` : ""}</span>
            {tickText(dxTick)}
          </button>
        {/key}
      {/if}
    </nav>
    <div class="readout rig" class:on={rig.connected}>
      <span class="led" title={rig.connected ? "Radio connected" : "No radio"}></span>
      {#if rig.connected && rig.freq_hz == null}
        <span class="lcd-text">CONNECTED</span>
        <span class="lcd-dim" title="Open a slice in SmartSDR to follow it">no slice</span>
      {:else if rig.connected}
        <span class="mono freq">{formatFreq(rig.freq_hz)}</span>
        <span class="lcd-dim">kHz</span>
        {#if rig.rig_mode}<span class="mode">{rig.rig_mode}</span>{/if}
        <span class="lcd-dim">{rig.band ?? "out of band"}</span>
        {#if rig.transmitting}<span class="tx" title="The radio is transmitting">TX</span>{/if}
      {:else}
        <span class="lcd-dim" title={rig.error ?? ""}>{rig.error ? "RADIO NOT RESPONDING" : "NO RADIO"}</span>
      {/if}
    </div>
    {#if wsjtx && (wsjtx.listening || wsjtx.error || wsjtx.adif_listening)}
      <button
        class="readout wsjtx"
        class:on={wsjtxLive}
        class:bad={!!(wsjtx.error || wsjtx.adif_error)}
        onclick={() => openSettings("wsjtx")}
        title={wsjtx.error || wsjtx.adif_error
          ? `WSJT-X: ${wsjtx.error || wsjtx.adif_error}`
          : wsjtxLive
            ? `WSJT-X: receiving data successfully${wsjtx.program ? ` from ${wsjtx.program}` : ""}`
            : wsjtx.last_heard
              ? `WSJT-X: listening; last heard at ${new Date(wsjtx.last_heard).toLocaleTimeString()}`
              : "WSJT-X: listening, nothing heard yet"}
      >
        <span class="led"></span><span class="lcd-dim">WSJT-X</span>
      </button>
    {/if}
    <div class="readout clock"><Clock /></div>
    <div class="hue" title="Accent colour: drag to choose, double-click to go back to amber">
      <input
        type="range"
        min="0"
        max="360"
        step="1"
        value={theme.hue ?? 35}
        aria-label="Accent colour"
        oninput={(e) => setHue(Number(e.currentTarget.value))}
        ondblclick={() => setHue(null)}
      />
    </div>
    <button
      class="theme-toggle"
      onclick={() => setTheme(theme.mode === "dark" ? "light" : "dark")}
      title="Switch to {theme.mode === 'dark' ? 'light' : 'dark'} mode"
      aria-label="Switch to {theme.mode === 'dark' ? 'light' : 'dark'} mode"
    >
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        {#if theme.mode === "dark"}
          <circle cx="12" cy="12" r="4" />
          <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
        {:else}
          <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
        {/if}
      </svg>
    </button>
    <WindowControls />
  </header>
  {/if}


  {#if showQuick}
    <QuickStart
      {contests}
      callsign={settings?.station.callsign ?? ""}
      makeSetup={(c) => newLogSetup(c)}
      onstart={quickCreate}
      onother={() => {
        quickStart = false;
        if (view) openLog();
      }}
      onsettings={settings ? quickSettings : undefined}
      oncancel={() => (quickStart = false)}
    />
  {/if}
  {#if showHome && settings}
    <FieldHome
      callsign={settings.station.callsign}
      locator={settings.station.locator}
      pairedWith={devices?.paired_with ? devices.paired_with.desktop_name || "your main logger" : ""}
      radio={settings.rig}
      status={rig}
      notice={showNotice ? notice : ""}
      {noticeIsError}
      onactivate={() => (quickStart = true)}
      oneveryday={homeEveryday}
      onopen={homeOpen}
      onpair={homePair}
      onconnect={reconnectRig}
      onradio={() => openSettings("radio")}
      onsettings={quickSettings}
    />
  {/if}
  {#if view && fieldView}
    <FieldView
      {view}
      radioKhz={rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null}
      radioMode={rig.connected ? (rig.rig_mode ?? null) : null}
      notice={showNotice ? notice : ""}
      {noticeIsError}
      onlog={logQso}
      onedit={(r) => (editRow = r)}
      ondelete={deleteQso}
      onpark={joined ? undefined : moveTo}
      onmenu={(e) => toggleMenu("log", e)}
      onsettings={openSetup}
      qrzEnabled={!!(settings?.qrz.enabled || settings?.qrz.hamqth)}
      chat={settings?.chat ?? null}
      stationCall={myCall()}
      onnew={() => ((quickStart = true), (quickHidden = false))}
      onsave={saveQso}
      clusterSpots={visibleSpots}
      {clusterStatus}
    />
  {:else if view}
    <main style:grid-template-columns={noSide ? "minmax(0, 1fr)" : `minmax(0, 1fr) 8px ${sideWidth}px`}>
      <div class="left" class:moving={!!leftDragging} bind:this={leftColumn}>
        <RoleBanner {view} />
        {#each leftOrder as b (b)}
          {#if b === "cluster" ? clusterMiddle : b === "strip" ? !view.contest.general && middleTiles.length > 0 && !pairOn : b !== "spectrum" || (viewMode.mode === "advanced" && entryBand in PLANS)}
            <div
              class="block {b}"
              class:dragged={leftDragging === b}
              class:sized={(b === "cluster" && clusterHeight != null) || (b === "strip" && stripHeight != null)}
              style:height={b === "cluster" && clusterHeight != null
                ? `${clusterHeight}px`
                : b === "strip" && stripHeight != null
                  ? `${within(stripHeight, rowLimits)}px`
                  : null}
              data-block={b}
            >
              {#if b === "cluster"}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="resize-edge"
                  class:top={!aboveLog("cluster")}
                  title="Drag to make the DX cluster taller or shorter; double-click to share the room with the log equally"
                  onpointerdown={(e) => dragClusterHeight(e)}
                  ondblclick={resetClusterHeight}
                ></div>
              {:else if b === "strip"}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="resize-edge"
                  class:top={!aboveLog("strip")}
                  title="Drag to make the row of panels taller or shorter; double-click for their own height"
                  onpointerdown={(e) => dragClusterHeight(e, "strip")}
                  ondblclick={() => {
                    stripHeight = null;
                    keep(STRIP_HEIGHT_KEY, null);
                  }}
                ></div>
              {/if}
              <button
                class="grip"
                aria-label="Move the {b === "spectrum" ? "band spectrum" : b === "entry" ? "entry line" : b === "cluster" ? "DX cluster" : b === "strip" ? "panels under the log" : "log"}: drag it up or down"
                title="Drag to move"
                tabindex="-1"
                onpointerdown={(e) => grabLeft(e, b)}
              ></button>
              {#if b === "spectrum"}
                <div class="spectrum-panel">
                  {#if assistedNote(view)}<p class="assist-note">{assistedNote(view)}</p>{/if}
                  <BandSpectrum
                    bind:this={spectrum}
                    band={entryBand}
                    freqKhz={rig.connected ? entryFreq : null}
                    spots={visibleSpots}
                    qsos={view.qsos}
                    onspot={(s) => entry?.workSpot(s)}
                    selected={typedCall}
                    onclear={() => entry?.clear()}
                    onlookup={(s) => (lookupSpot = s)}
                    chatOn={!!settings?.chat.enabled}
                    general={view.contest.general}
                    myCall={myCall()}
                    locator={view.setup.station.locator}
                  />
                </div>
              {:else if b === "entry"}
                <EntryLine
                  bandLock={view && !view.contest.general && multiSingle(view.setup.categories) ? bandLock(view.qsos) : null}
                  {operators}
                  bind:operator
                  bind:this={entry}
                  bind:check
                  bind:call={typedCall}
                  spots={visibleSpots}
                  qsos={view.qsos}
                  bind:band={entryBand}
                  bind:freqKhz={entryFreq}
                  ongoband={goToBand}
                  onedit={editLast}
                  onnotice={say}
                  onspotbox={(s) => (spotBox = { ...s, quick: true })}
                  onlookup={(s) => (lookupSpot = s)}
                  contest={view.contest}
                  huntSpots={parkSpotsSide || parkSpotsMiddle}
                  setup={view.setup}
                  {rig}
                  {logVersion}
                  {worked}
                  qrzEnabled={!!(settings?.qrz.enabled || settings?.qrz.hamqth)}
                  keyer={settings?.keyer ?? null}
                  onkeyerchange={saveKeyer}
                  onkeyersettings={() => openSettings("keyer")}
                  onlog={logQso}
                  onmove={() => (moveDialog = true)}
                />
              {:else if b === "strip"}
                {@render scorePanel(true)}
              {:else if b === "cluster"}
                <div>
                  <ClusterPanel
                    spots={visibleSpots}
                    status={clusterStatus}
                    qsos={view.qsos}
                    onspot={(s) => entry?.workSpot(s)}
                    onlookup={(s) => (lookupSpot = s)}
                    onsettings={() => openSettings("cluster")}
                    onlogin={useClusterLogin}
                    onspotbox={openSpotBox}
                    alertSpotted={settings?.cluster.alert_spotted ?? true}
                    myCall={myCall()}
                    onmove={moveCluster}
                    middle
                    chatOn={!!settings?.chat.enabled}
                    assistNote={assistedNote(view)}
                    general={view.contest.general}
                    locator={view.setup.station.locator}
                  />
                </div>
              {:else if pairOn}
                <div class="pair" bind:this={pairEl} style:grid-template-columns="minmax(0, {logShare}fr) 10px minmax(0, {100 - logShare}fr)">
                  <div class="pairlog">{@render logTable()}</div>
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="pairedge"
                    title="Drag to give the log or the panels more of the width; double-click to share it as at first"
                    onpointerdown={dragShare}
                    ondblclick={() => {
                      logShare = LOG_SHARE_DEFAULT;
                      keep(SHARE_KEY, null);
                    }}
                  ></div>
                  <div class="pairtiles" class:nocluster={!middleColumns.some((c) => c.includes("cluster"))} style:--cols={Math.max(1, middleColumns.filter((c) => !c.includes("cluster")).length)}>
                    {@render scorePanel(true, true)}
                  </div>
                </div>
              {:else}
                <div>
                  {@render logTable()}
                </div>
              {/if}
            </div>
          {/if}
        {/each}
        {#if leftDragging}<div class="drop" style:top="{leftDropY}px" aria-hidden="true"></div>{/if}
      </div>
      <!-- A focusable separator is the ARIA pattern for a resize handle. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="splitter"
        class:gone={noSide}
        role="separator"
        aria-orientation="vertical"
        aria-label="Side panel width"
        aria-valuenow={sideWidth}
        aria-valuemin={SIDE_MIN}
        aria-valuemax={SIDE_MAX}
        tabindex="0"
        title="Drag to resize the side panels"
        onpointerdown={dragSide}
        onkeydown={nudgeSide}
      ></div>
      {#key tilesKey}
        {@render scorePanel(false)}
      {/key}
    </main>
  {:else if !showQuick && !(showHome && settings)}
    <section class="welcome">
      <h1><Brand size={52} /></h1>
      <p class="tagline">Contest and DX logging for amateur radio</p>
      {#if !database?.path}
        <!-- No database open yet: it's opened (or made) here, as the user's own choice, so
             that macOS asks about the folder when they do it. -->
        <div class="reopen">
          {#if database?.last_path}
            <button class="primary" onclick={() => openDatabase(database!.last_path, false)} title={database.last_path}>
              Open {fileName(database.last_path)}
            </button>
            <p class="muted small">
              Your database, in {folderName(database.last_path)}: all your logs are in it. macOS may ask whether QSOXchange
              can use that folder: choose Allow.
            </p>
            {#if settings}
              <label class="check small">
                <input
                  type="checkbox"
                  checked={opensDatabaseAtStart()}
                  onchange={(e) => saveOpenDatabase(e.currentTarget.checked)}
                />
                Open it when QSOXchange starts
              </label>
            {/if}
          {:else if database}
            <button class="primary" onclick={() => openDatabase(null, true)}>Create my database</button>
            <p class="muted small">
              One file, {database.default_path}, holds all your logs: everyday logging and each contest get a log of their
              own in it. macOS may ask whether QSOXchange can use your Documents folder: choose Allow.
            </p>
          {/if}
        </div>
        <div class="actions">
          <button onclick={pickDatabase}>Open a database…</button>
          {#if database?.last_path}
            <button onclick={() => openDatabase(null, true)} title={database.default_path}>Use the default one</button>
          {/if}
          <button onclick={createDatabaseElsewhere}>Create one elsewhere…</button>
        </div>
        {#if pendingImport}
          <p class="muted small">{fileName(pendingImport)} will be imported as a log once your database is open.</p>
        {/if}
      {:else}
        <div class="choose">
          <h2>Choose a log</h2>
          <LogChooser
            logs={database.logs}
            {contests}
            database={database.path}
            offer={pendingImport ?? database.previous_log}
            onopen={openLogById}
            onnew={() => newLog()}
            onimport={importFile}
            onoffer={() => {
              const f = pendingImport ?? database?.previous_log;
              pendingImport = null;
              if (f) importLog(f);
            }}
            onrename={renameLog}
            ondelete={deleteLog}
            onpin={pinLog}
            onchange={pickDatabase}
          />
        </div>
      {/if}
      {#each contestErrors as err}
        <p class="error">{err}</p>
      {/each}
      {#if version}<p class="muted">Version {version}</p>{/if}
    </section>
  {/if}
</div>

{#if handoff && database}
  {#await import("$lib/components/HandoffDialog.svelte") then { default: HandoffDialog }}
    <HandoffDialog
      path={handoff.path}
      preview={handoff.preview}
      logs={database.logs}
      onview={(v) => setView(v)}
      onopenlog={(id) => {
        handoff = null;
        openLogById(id);
      }}
      onclose={() => {
        handoff = null;
        refreshDatabase().catch(() => {});
        refocus();
      }}
    />
  {/await}
{/if}
{#if sendFailed}
  <Modal title="Couldn't send to the main logger" onclose={() => (sendFailed = "")}>
    <div class="send-failed">
      <p class="bad">{sendFailed}</p>
      {#await import("$lib/components/ConnectionCheck.svelte") then { default: ConnectionCheck }}
        <ConnectionCheck address={devices?.paired_with?.address ?? ""} />
      {/await}
      <p class="muted">
        No network where you are? {isMobile ? "☰ › Send a hand-off file… sends the log to the main logger by email, Drive or Nearby Share" : "Log › Save a hand-off file… saves the log to carry to the main logger"} instead.
      </p>
    </div>
    {#snippet footer()}
      <button
        onclick={() => {
          sendFailed = "";
          sendToDesktop();
        }}>Save a hand-off file…</button
      >
      <button class="primary" onclick={() => (sendFailed = "")}>Close</button>
    {/snippet}
  </Modal>
{/if}
{#if sent}
  {@const r = sent}
  <Modal title={r.added ? "Sent to the main logger" : "Already sent"} onclose={() => (sent = null)}>
    <div class="pair-ask">
      {#if r.added}
        <p>
          The main logger took <strong>{r.added === 1 ? "1 new contact" : `${r.added.toLocaleString()} new contacts`}</strong> into “{r.log_name}”.
        </p>
        {#if r.repeats}<p class="muted">The other {r.repeats.toLocaleString()} {r.repeats === 1 ? "was" : "were"} there from an earlier send.</p>{/if}
      {:else}
        <p>
          Nothing new to send. The main logger already has all {r.repeats === 1 ? "1 contact" : `${r.repeats.toLocaleString()} contacts`} in this log, in
          “{r.log_name}”.
        </p>
        <p class="muted">Log more contacts here and send again: only the new ones go.</p>
      {/if}
    </div>
    {#snippet footer()}
      <button class="primary" onclick={() => (sent = null)}>OK</button>
    {/snippet}
  </Modal>
{/if}
{#if received}
  {@const r = received}
  <Modal title="Contacts from the field" top onclose={() => (received = null)}>
    <div class="pair-ask">
      <p>
        <strong>{r.device_name || "A field logger"}</strong> sent {r.added === 1 ? "1 new contact" : `${r.added.toLocaleString()} new contacts`}
        into {r.new_log ? "a new log," : ""} “{r.log_name}”{r.repeats ? `; ${r.repeats.toLocaleString()} ${r.repeats === 1 ? "was" : "were"} here already` : ""}.
      </p>
    </div>
    {#snippet footer()}
      <button onclick={() => (received = null)}>OK</button>
      <button
        class="primary"
        onclick={() => {
          const id = r.log_id;
          received = null;
          openLogById(id);
        }}>Open that log</button
      >
    {/snippet}
  </Modal>
{/if}
{#each pairAsks.slice(0, 1) as ask (ask.id)}
  <Modal title="Pair a field logger?" top onclose={() => answerPairing(ask.id, false)}>
    <div class="pair-ask">
      <p><strong>{ask.device_name}</strong> wants to pair with this computer and send it contacts.</p>
      <p class="pair-code">{ask.code}</p>
      <p class="muted">Accept only if the field logger shows the same code.</p>
    </div>
    {#snippet footer()}
      <button onclick={() => answerPairing(ask.id, false)}>Refuse</button>
      <button class="primary" onclick={() => answerPairing(ask.id, true)}>Accept</button>
    {/snippet}
  </Modal>
{/each}
{#if shareDialog}
  {#await import("$lib/components/ShareDialog.svelte") then { default: ShareDialog }}
    <ShareDialog
      onclose={() => {
        shareDialog = false;
        api.shareStatus().then((s) => (sharedOperators = s.operators)).catch(() => {});
        refocus();
      }}
    />
  {/await}
{/if}

{#if joinDialog}
  {#await import("$lib/components/JoinDialog.svelte") then { default: JoinDialog }}
    <JoinDialog
      myCall={settings?.station.callsign ?? ""}
      onjoined={joinedShared}
      onclose={() => {
        joinDialog = false;
        refocus();
      }}
    />
  {/await}
{/if}

{#if reportDialog && view}
  <ContestReportDialog {view} onclose={() => (reportDialog = false)} />
{/if}
{#if multTrace && view}
  {#await import("$lib/components/MultTraceDialog.svelte") then { default: MultTraceDialog }}
    <MultTraceDialog {view} onclose={() => (multTrace = false)} />
  {/await}
{/if}

{#if replayDialog && view}
  <ScoreReplayDialog {view} onclose={() => (replayDialog = false)} />
{/if}

{#if qtcDialog && view}
  {#await import("$lib/components/QtcDialog.svelte") then { default: QtcDialog }}
    <QtcDialog
      defaultTo={[...view.qsos].reverse().find((r) => !r.qtc)?.call ?? ""}
      bands={view.contest.bands}
      modes={view.contest.modes}
      band={rig.connected && rig.band && view.contest.bands.includes(rig.band) ? rig.band : (view.qsos.at(-1)?.band ?? view.contest.bands[0])}
      mode={view.contest.modes[0]}
      freqKhz={rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null}
      onsent={(change) => {
        if (view) setView(applyChange(view, change), change);
      }}
      onclose={() => {
        qtcDialog = false;
        refocus();
      }}
    />
  {/await}
{/if}

{#if lookupSpot}
  {#await import("$lib/components/StationLookupDialog.svelte") then { default: StationLookupDialog }}
    <StationLookupDialog
      spot={lookupSpot}
      myLocator={view?.setup.station.locator || settings?.station.locator || ""}
      myCall={view?.setup.station.callsign || settings?.station.callsign || ""}
      qrzEnabled={!!(settings?.qrz.enabled || settings?.qrz.hamqth)}
      onwork={(sp) => entry?.workSpot(sp)}
      onclose={() => {
        lookupSpot = null;
        refocus();
      }}
    />
  {/await}
{/if}

{#if chooserDialog && database?.path}
  <Modal title="Your logs" onclose={() => ((chooserDialog = false), refocus())} huge>
    <LogChooser
      logs={database.logs}
      {contests}
      database={database.path}
      current={view ? Number(view.path.split("#").pop()) : null}
      offer={pendingImport ?? database.previous_log}
      onopen={openLogById}
      onnew={() => ((chooserDialog = false), newLog())}
      onimport={importFile}
      onoffer={() => {
        const f = pendingImport ?? database?.previous_log;
        pendingImport = null;
        if (f) importLog(f);
      }}
      onrename={renameLog}
      ondelete={deleteLog}
      onpin={pinLog}
      onchange={() => ((chooserDialog = false), pickDatabase())}
    />
  </Modal>
{/if}

{#if moveDialog && view}
  {#await import("$lib/components/MoveDialog.svelte") then { default: MoveDialog }}
    <MoveDialog
      contest={view.contest}
      current={view.setup.sent_number}
      onsave={moveTo}
      onclose={() => {
        moveDialog = false;
        refocus();
      }}
    />
  {/await}
{/if}

{#if setupDialog && settings}
  <SetupDialog
    {contests}
    log={setupDialog.log}
    tab={setupDialog.tab}
    {settings}
    device={deviceTab}
    onsave={saveSetupDialog}
    onlogchange={setView}
    onclusterlogin={(login) => {
      if (settings) settings.cluster.callsign = login;
    }}
    onctychange={async () => {
      const v = await api.getLog();
      if (v) setView(v);
    }}
    oncodeschange={async () => {
      await reloadContests();
      const v = await api.getLog();
      if (v) setView(v);
    }}
    onclose={() => {
      setupDialog = null;
      keyerDraft = null;
      rigDraft = null;
      refocus();
    }}
  />
{/if}

{#if aboutDialog}
  {#await import("$lib/components/AboutDialog.svelte") then { default: AboutDialog }}
    <AboutDialog
      {version}
      checkUpdates={settings?.check_updates ?? true}
      oncheckupdates={settings ? saveCheckUpdates : undefined}
      openDatabase={opensDatabaseAtStart()}
      onopendatabase={settings ? saveOpenDatabase : undefined}
      onsetup={settings
        ? () => {
            aboutDialog = false;
            welcomeWizard = true;
          }
        : undefined}
      onresetlayout={() => {
        aboutDialog = false;
        resetLayout();
      }}
      onclose={() => {
        aboutDialog = false;
        refocus();
      }}
    />
  {/await}
{/if}

<!-- Settings' Radio, Rotator, Antenna and Keyer tabs: the same panes as their windows, each with its own Connect or Save. -->
{#snippet deviceTab(which: DeviceTab)}
  {#if settings && which === "radio"}
    <RigDialog inline initial={settings.rig} status={rig} onconnect={connectRig} ondraft={(r) => (rigDraft = r)} onclose={() => (setupDialog = null)} />
  {:else if settings && which === "rotator"}
    <RotatorDialog inline initial={settings.rotator} status={rotator.status} onconnect={connectRotator} onclose={() => (setupDialog = null)} />
  {:else if settings && which === "antenna"}
    <AntennaDialog
      inline
      initial={settings.antenna}
      radioHz={rig.connected ? rig.freq_hz : null}
      onconnect={connectAntenna}
      onclose={() => (setupDialog = null)}
    />
  {:else if settings && which === "keyer"}
    <KeyerDialog
      inline
      initial={settings.keyer}
      radioConnected={rig.connected}
      tci={settings.rig.kind === "tci"}
      mycall={myCall()}
      cwFirst={entry?.inCw() ?? false}
      ondraft={(k) => (keyerDraft = k)}
      onsave={saveKeyer}
      onclose={() => (setupDialog = null)}
    />
  {/if}
{/snippet}

{#if welcomeWizard && settings}
  {#await import("$lib/components/WelcomeWizard.svelte") then { default: WelcomeWizard }}
    <WelcomeWizard
      {settings}
      onfinish={finishWelcome}
      onradio={() => (rigDialog = true)}
    />
  {/await}
{/if}

{#if rigDialog && settings}
  <RigDialog
    initial={settings.rig}
    status={rig}
    onconnect={connectRig}
    onclose={() => {
      rigDialog = false;
      refocus();
    }}
  />
{/if}

{#if updates.reviewing}
  {#await import("$lib/components/ReleaseNotesDialog.svelte") then { default: ReleaseNotesDialog }}
    <ReleaseNotesDialog />
  {/await}
{/if}

{#if spotBox}
  {#await import("$lib/components/SpotDialog.svelte") then { default: SpotDialog }}
    <SpotDialog
      call={spotBox.call}
      freqKhz={spotBox.freq}
      comment={spotBox.comment}
      quick={spotBox.quick}
      worked={spotBox.worked ?? null}
      mode={spotBox.mode ?? ""}
      reference={spotBox.reference ?? ""}
      spotter={myCall()}
      connected={clusterStatus.connected}
      onsent={(said, problem) => {
        spotBox = null;
        say(`Spotted: ${said}`, problem);
        refocus();
      }}
      onclose={() => {
        spotBox = null;
        refocus();
      }}
    />
  {/await}
{/if}

{#if selfSpot && view}
  {@const close = () => {
    selfSpot = null;
    refocus();
  }}
  <Modal title="Do you want to spot yourself?" top onclose={close}>
    <p class="selfspot">You're online, so you can let the hunters know now. Nothing is posted until you press Spot.</p>
    <SelfSpotForm
      {view}
      radioKhz={rig.connected && rig.freq_hz != null ? rig.freq_hz / 1000 : null}
      radioMode={rig.connected ? rig.rig_mode : null}
      only={selfSpot}
      closeLabel="Not now"
      focus
      onclose={close}
    />
    <p class="selfspot muted">You can still spot yourself later, with <b>Spot me</b> under Park activation.</p>
  </Modal>
{/if}

{#if editRow && view}
  {#await import("$lib/components/EditQsoDialog.svelte") then { default: EditQsoDialog }}
    <EditQsoDialog
      row={editRow}
      contest={view.contest}
      qrzEnabled={!!(settings?.qrz.enabled || settings?.qrz.hamqth)}
      onsave={saveQso}
      ondelete={deleteQso}
      onclose={() => {
        editRow = null;
        refocus();
      }}
    />
  {/await}
{/if}

{#if yearOpen && view}
  {#await import("$lib/components/YearReviewDialog.svelte") then { default: YearReviewDialog }}
    <YearReviewDialog qsos={view.qsos} locator={view.setup.station.locator} call={view.setup.station.callsign} onclose={() => (yearOpen = false)} />
  {/await}
{/if}
{#if timelapseOpen && view}
  {#await import("$lib/components/TimelapseDialog.svelte") then { default: TimelapseDialog }}
    <TimelapseDialog qsos={view.qsos} locator={view.setup.station.locator} call={view.setup.station.callsign} onclose={() => (timelapseOpen = false)} />
  {/await}
{/if}
{#if celebration}
  {#key celebration}
    <NewOneBanner what={celebration} onclose={() => (celebration = null)} />
  {/key}
{/if}
{#if stormShown}
  <div class="spotted-alert storm" class:up={fieldView} role="alert">
    <div class="sbody">
      <span class="you">{stormShown.kind === "strike" ? "LIGHTNING" : stormShown.kind === "storm" ? "STORM WATCH" : "WIND WATCH"}</span>
      <span>{stormShown.text}</span>
      <span class="muted">{stormShown.kind === "strike" ? "Lightning data: Blitzortung.org and its contributors (CC BY-SA 4.0)" : `From the forecast for ${storm.where}`}: Settings › Weather alerts</span>
      <span class="sguard">
        {#if stormGuarding}
          {#if (protectCfg.antennas_act !== "off" && protectCfg.switches.length > 0) && protectCfg.plug.act !== "off" && !guard.antennas && !guard.power}
            <button disabled={guard.busy} onclick={() => protectStation(protectCfg, { antennas: true, power: true })}
              ><ProtectIcon kind="antenna" /><ProtectIcon kind="power" /> Disconnect and power off</button
            >
          {/if}
          {#if (protectCfg.antennas_act !== "off" && protectCfg.switches.length > 0)}
            <button disabled={guard.busy} onclick={() => (guard.antennas ? restoreStation : protectStation)(protectCfg, { antennas: true, power: false })}
              ><ProtectIcon kind="antenna" /> {guard.antennas ? "Reconnect antennas" : "Disconnect antennas"}</button
            >
          {/if}
          {#if protectCfg.plug.act !== "off"}
            <button disabled={guard.busy} onclick={() => (guard.power ? restoreStation : protectStation)(protectCfg, { antennas: false, power: true })}
              ><ProtectIcon kind="power" /> {guard.power ? "Power back on" : "Power off"}</button
            >
          {/if}
        {/if}
        <button
          onclick={cancelStorm}
          title="Close this warning, don't warn about this storm again, and do nothing by itself for it (what's done already stays done)"
          >Cancel</button
        >
      </span>
      {#if stormGuarding}
        {#if protectDue && !guard.busy}
          {@const what = [protectCfg.antennas_act === "auto" && !guard.antennas ? "antennas disconnect" : "", protectCfg.plug.act === "auto" && !guard.power ? "power goes off" : ""].filter(Boolean).join(", ")}
          <span>{what.charAt(0).toUpperCase() + what.slice(1)} by itself at {new Date(protectDue).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })} ({protectCfg.within_minutes} min before)</span>
        {/if}
        {#if guard.busy}<span class="muted">Working…</span>{:else if guard.said}<span class:sbad={guard.bad}>{guard.said}</span>{/if}
      {/if}
    </div>
    <button class="sclose" onclick={() => (stormShown = null)} aria-label="Hide" title="Hide this warning (it shows again if the storm comes nearer)">✕</button>
  </div>
{/if}
{#if spottedAlert}
  {@const s = spottedAlert}
  <div class="spotted-alert" class:up={fieldView} role="alert">
    <button
      class="sbody"
      onclick={() => {
        if (!spottedTest) entry?.workSpot(s);
        spottedAlert = null;
      }}
      title={spottedTest ? "A test: click to close" : "Go to that frequency"}
    >
      <span class="you">SPOTTED</span>
      <span><b class="mono">{s.call}</b> on <b class="mono">{s.freq_khz.toFixed(1)}</b> by {s.spotter} at {hhmmUtc(s.time)}</span>
      {#if s.comment}<span class="muted">{s.comment}</span>{/if}
    </button>
    <button class="sclose" onclick={() => (spottedAlert = null)} aria-label="Dismiss">✕</button>
  </div>
{/if}
{#if neededAlert && !spottedAlert}
  {@const n = neededAlert}
  <div class="spotted-alert" class:up={fieldView} role="alert">
    <button
      class="sbody"
      onclick={() => {
        if (n.spot) entry?.workSpot(n.spot);
        neededAlert = null;
      }}
      title={n.spot ? "Go to that frequency" : "Decoded in WSJT-X: click to close"}
    >
      <span class="you">{n.title}</span>
      <span><b class="mono">{n.call}</b> on <b class="mono">{n.band}</b></span>
      <span class="muted">{n.detail}</span>
    </button>
    {#if n.heading && rotator.status.set_up}
      <button
        class="sturn"
        onclick={() => turnToCall(n.call).then((m) => say(m))}
        title="Turn the rotator to {n.call}, the short path ({Math.round(n.heading.short)}°)">Turn {Math.round(n.heading.short)}°</button
      >
    {/if}
    <button class="sclose" onclick={() => (neededAlert = null)} aria-label="Dismiss">✕</button>
  </div>
{/if}
{#if menuOpen}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="menuveil" onclick={() => (menuOpen = null)}></div>
  <div class="dropmenu" role="menu" style:left="{menuAt.x}px" style:top="{menuAt.y}px">
    {#if menuOpen === "more"}
      {#if tucked.includes("settings")}<button role="menuitem" onclick={() => menuDo(openSetup)} disabled={!settings}>Settings…</button>{/if}
      {#if tucked.includes("awards")}<button role="menuitem" onclick={() => menuDo(() => (awardsOpen = true))} disabled={!view || !general}>Awards</button>{/if}
      {#if tucked.includes("mission")}<button role="menuitem" onclick={() => menuDo(openMission)} disabled={!view}>Mission control</button>{/if}
      {#if tucked.includes("views")}<button role="menuitem" onclick={() => (menuOpen = "view")}>View ▸</button>{/if}
      {#if tucked.includes("about")}<button role="menuitem" onclick={() => menuDo(() => (aboutDialog = true))}>About</button>{/if}
      {#if narrowTitle}
        <hr />
        <label class="menuhue" title="Accent colour: drag to choose, double-click to go back to amber">
          Accent colour
          <span class="hue">
            <input
              type="range"
              min="0"
              max="360"
              step="1"
              value={theme.hue ?? 35}
              oninput={(e) => setHue(Number(e.currentTarget.value))}
              ondblclick={() => setHue(null)}
            />
          </span>
        </label>
      {/if}
    {:else if menuOpen === "view"}
      {#each VIEW_MODES.filter((m) => m.id !== "pota" || view?.contest.number_rules === "pota") as m (m.id)}
        <button role="menuitemradio" aria-checked={viewMode.mode === m.id} onclick={() => menuDo(() => setViewMode(m.id))} title={m.title}>
          {viewMode.mode === m.id ? "● " : "○ "}{m.name}
        </button>
      {/each}
      <hr />
      {#if view && !view.contest.general}
        <button role="menuitem" onclick={() => menuDo(toggleBeside)} title="In a contest log: the log on the left and the panels (Pace, Missing mults, the gauges, the DX cluster) on the right, side by side, where the window's wide enough; or the panels under the log">{logBeside ? "✓ " : ""}Log beside the panels</button>
      {/if}
      <button role="menuitem" onclick={() => menuDo(resetLayout)} title="Both columns back in their first order, the side panel its first width, and this view's panels as it started">Reset panel layout</button>
    {:else if menuOpen === "log"}
      <button role="menuitem" onclick={() => menuDo(newLog)} disabled={!contests.length || joined} title={joined ? "You're on another computer's log: leave it first" : ""}>New log…</button>
      <button role="menuitem" onclick={() => menuDo(openLog)} disabled={joined} title={joined ? "You're on another computer's log: leave it first" : ""}>Open log…</button>
      <hr />
      <button
        role="menuitem"
        onclick={() => menuDo(pickDatabase)}
        disabled={joined}
        title={joined ? "You're on another computer's log: leave it first" : `Switch to another database file (.qsodb)${database?.path ? `. Open now: ${database.path}` : ""}`}>Open database…</button
      >
      <button
        role="menuitem"
        onclick={() => menuDo(createDatabaseElsewhere)}
        disabled={joined}
        title={joined ? "You're on another computer's log: leave it first" : "Start a new, empty database file, e.g. for a club or a DXpedition"}>New database…</button
      >
      <hr />
      <button role="menuitem" onclick={() => menuDo(chooseAdifImport)} disabled={!view || joined} title={joined ? "The host imports contacts" : "Add contacts from an ADIF file to this log"}>Import ADIF…</button>
      <button role="menuitem" onclick={() => menuDo(() => (adifDialog = { kind: "export" }))} disabled={!view || joined} title={joined ? "The host exports the log" : ""}>Export ADIF…</button>
      {#if devices?.paired_with}
        <hr />
        {#if devices.paired_with.address}
          <button role="menuitem" onclick={() => menuDo(sendToMainLogger)} disabled={!view || joined} title="Send this log's new contacts to {devices.paired_with.desktop_name || 'your main logger'} over the network">Send to main logger</button>
        {/if}
        <button role="menuitem" onclick={() => menuDo(sendToDesktop)} disabled={!view || joined} title={isMobile ? "No network? Send this log as a signed file to your main logger (email, Drive, Nearby Share)" : "No network? Save this log as a signed file to carry to your main logger"}>{isMobile ? "Send a hand-off file…" : "Save a hand-off file…"}</button>
        <button role="menuitem" onclick={() => menuDo(shareWithField)} disabled={!view || joined} title="Two field loggers on one activation: this log's contacts to the other, so it counts them for the activation and the dupe checks (they still go home from this one)">Share with another field logger…</button>
        <button role="menuitem" onclick={() => menuDo(takeFieldShare)} disabled={joined} title="The contacts another field logger shared: counted here for the activation and the dupes, and sent home from that one">Take another field logger's contacts…</button>
      {/if}
      {#if devices?.devices.some((d) => !d.unpaired)}
        <button role="menuitem" onclick={() => menuDo(takeHandoff)} disabled={joined} title="Add the contacts in a hand-off file a paired field logger saved">Take a hand-off file…</button>
      {/if}
      {#if view?.contest.number_rules === "pota"}
        <hr />
        <button
          role="menuitem"
          onclick={() => menuDo(exportPotaFiles)}
          disabled={joined}
          title="The files the park programs take: for pota.app, one for each POTA park and UTC day (CALL@PARK-YYYYMMDD.adi); for the WWFF (VKFF) log manager, one for each reference (CALL@REF YYYYMMDD.adi)">Park upload files…</button
        >
        {#if POTA_UPLOAD_ALLOWED}
          <button role="menuitem" onclick={() => menuDo(uploadPota)} disabled={joined} title="Send the POTA parks' files to pota.app, signed in as set in Settings › Integrations › POTA">Upload to POTA</button>
        {/if}
      {/if}
      {#if !general}
        <hr />
        <button role="menuitem" onclick={() => menuDo(showCabrillo)} disabled={!view || joined} title={joined ? "The host makes the Cabrillo file" : ""}>Cabrillo…</button>
        <button role="menuitem" onclick={() => menuDo(exportScoreSheet)} disabled={!view || joined} title={joined ? "The host makes the score sheet" : "Per-band sheet with distance and points for each contact"}>Score sheet</button>
        {#if view && view.contest.number_rules !== "pota" && view.contest.number_rules !== "sota"}
          <button role="menuitem" onclick={() => menuDo(() => (reportDialog = true))} title="How the contest went: the score, each band, the rate hour by hour, time off, slow hours, where, dupes and the year before, to copy as text">Contest report…</button>
          <button role="menuitem" onclick={() => menuDo(() => (multTrace = true))} title="Each contact's multipliers: what it gave towards each, new or which contact had it first, and why a contact counts for none">Multipliers, contact by contact…</button>
          <button role="menuitem" onclick={() => menuDo(() => (replayDialog = true))} title="Play the contest back, or go to any minute of it: the score, contacts, multipliers and rate then, against the year before">Score replay…</button>
          <button role="menuitem" onclick={() => menuDo(() => openHud("hud"))} title="A small window kept on top of every other: the score, the rate and the time since the last contact">Mini HUD</button>
          <button role="menuitem" onclick={() => menuDo(() => openHud("ophud"))} title="For a multi-operator station: each operator's contacts, rate and share of the time on the air, in a small window kept on top">Operator HUD</button>
        {/if}
      {/if}
      {#if view && (view.contest.scoring.qtc_points ?? 0) > 0}
        <button role="menuitem" onclick={() => menuDo(() => (qtcDialog = true))} title="Send QTCs: report earlier contacts to a European station for extra points (Ctrl+Z)">QTC…</button>
      {/if}
      <hr />
      {#if joined}
        <p class="menunote">
          {#if remote.status === "reconnecting"}
            Lost {remote.hostCall} · rejoining (try {remote.attempt})…
          {:else}
            Logging into {remote.hostCall}'s log as {remote.you} · {remote.operators.length} on ({remote.operators.join(", ")})
          {/if}
        </p>
        <button role="menuitem" onclick={() => menuDo(leaveShared)}>Leave the shared log</button>
      {:else}
        <button role="menuitem" onclick={() => menuDo(() => (joinDialog = true))} title="Log into a log another computer is sharing, as in a multi-operator station">Join shared log…</button>
        <button role="menuitem" onclick={() => menuDo(() => (shareDialog = true))} disabled={!view} title="Let other computers log into this log">
          {sharedOperators.length ? `Sharing (${sharedOperators.length})…` : "Share this log…"}
        </button>
      {/if}
      <!-- On a phone there's no title bar: About (the version, the diagnostics report, Report a problem) is here. -->
      {#if isMobile}
        <hr />
        <button role="menuitem" onclick={() => menuDo(() => (aboutDialog = true))}>About, and the diagnostics report</button>
      {/if}
    {/if}
  </div>
{/if}
{#if closeAsk}
  <Modal
    title="Close without logging {closeAsk}?"
    onclose={() => {
      closeAsk = null;
      refocus();
    }}
  >
    <p>{closeAsk} is on the entry line but hasn't been logged. Close QSOXchange without logging it?</p>
    {#snippet footer()}
      <button
        class="primary"
        onclick={() => {
          closeAsk = null;
          refocus();
        }}>Go back and log it</button
      >
      <button class="danger" onclick={() => api.quitNow()}>Close without logging</button>
    {/snippet}
  </Modal>
{/if}
{#if openingsOpen && view}
  {#await import("$lib/components/BandOpeningsDialog.svelte") then { default: BandOpeningsDialog }}
    <BandOpeningsDialog qsos={view.qsos} onclose={() => (openingsOpen = false)} />
  {/await}
{/if}
{#if awardsOpen && view}
  {#await import("$lib/components/AwardsDialog.svelte") then { default: AwardsDialog }}
    <AwardsDialog
      qsos={view.qsos}
      myCall={view.setup.station.callsign}
      potaLog={view.contest.number_rules === "pota"}
      onclose={() => (awardsOpen = false)}
      ondxcc={() => {
        awardsOpen = false;
        awardMissing = false;
        awardOpen = true;
      }}
    />
  {/await}
{/if}
{#if awardOpen && view}
  {#await import("$lib/components/DxccAwardDialog.svelte") then { default: DxccAwardDialog }}
    <DxccAwardDialog qsos={view.qsos} missing={awardMissing} onrequest={joined ? undefined : markQslRequested} onclose={() => (awardOpen = false)} />
  {/await}
{/if}
{#if adifDialog && view}
  {#await import("$lib/components/AdifDialog.svelte") then { default: AdifDialog }}
    <AdifDialog
      kind={adifDialog.kind}
      file={adifDialog.file}
      {general}
      rows={view.qsos}
      initial={adifDialog.kind === "export" && general ? range : { from: "", to: "" }}
      onimport={importAdif}
      onexport={exportAdif}
      onclose={() => {
        adifDialog = null;
        refocus();
      }}
    />
  {/await}
{/if}

{#if cabrillo != null}
  {#await import("$lib/components/CabrilloDialog.svelte") then { default: CabrilloDialog }}
    <CabrilloDialog
      text={cabrillo}
      findings={cabrilloFindings}
      onsave={saveCabrillo}
      onedit={(n, call) => {
        // The check counts contacts in log order, as the log view lists them.
        const rows = view?.qsos ?? [];
        const row = rows[n - 1]?.call.toUpperCase() === call ? rows[n - 1] : rows.find((r) => r.call.toUpperCase() === call);
        if (!row) return;
        cabrillo = null;
        editRow = row;
      }}
      onclose={() => {
        cabrillo = null;
        refocus();
      }}
    />
  {/await}
{/if}

<style>
  .send-failed {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(560px, 88vw);
    max-height: 70vh;
    overflow: auto;
  }
  .send-failed p {
    margin: 0;
  }
  .send-failed .bad {
    color: var(--bad);
  }
  .pair-ask {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(380px, 85vw);
  }
  .pair-ask p {
    margin: 0;
  }
  .pair-code {
    font-size: 2rem;
    font-family: var(--mono, monospace);
    letter-spacing: 0.1em;
    text-align: center;
    color: var(--accent);
  }
  .selfspot {
    margin: 0 0 8px;
    font-size: 0.85rem;
  }
  .app {
    display: grid;
    grid-template-rows: auto auto 1fr;
    /* Never wider than the window, whatever the toolbar holds, so the side
       column can't be pushed off the right edge. */
    grid-template-columns: minmax(0, 1fr);
    height: 100vh;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    overflow: hidden;
    padding: 8px 14px;
    background: linear-gradient(var(--panel-2), var(--panel));
    border-bottom: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.3);
  }
  .title {
    display: flex;
    gap: 14px;
    align-items: center;
    /* Never squeezed by the menu: the callsign at its end is cut off if the box is narrower than what's in it. The log's
       name, which can be dropped, is what gives way (below). */
    flex: none;
    white-space: nowrap;
    overflow: hidden;
  }
  .title .version {
    font-size: 0.75rem;
    color: var(--muted);
    align-self: flex-end;
    margin: 0 0 3px -6px;
  }
  .title .contest {
    padding-left: 14px;
    border-left: 1px solid var(--border);
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    /* Only with room to spare: as the window narrows it shortens, and goes before the callsign or the menu do. */
    max-width: min(16rem, calc(100vw - 1400px));
  }
  /* Minimal: as little as can be. The UTC clock goes (the computer has one); the radio readout takes only the room it needs. */
  header.minimal .clock {
    display: none;
  }
  header.minimal .rig {
    min-width: 0;
  }
  @media (max-width: 1400px) {
    .title .contest,
    .title .version,
    header > .hue {
      display: none;
    }
  }
  .title .call {
    font-weight: 700;
    color: var(--accent);
  }
  /* Recessed LCD windows, like a transceiver's display. */
  /* The readouts and controls keep their size: it's the menu that gives way. */
  .readout,
  header > .hue,
  .theme-toggle {
    flex: none;
  }
  .menuhue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }
  .readout {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 3px 12px;
    min-height: 32px;
    background: var(--readout-bg);
    border: 1px solid var(--readout-border);
    border-radius: var(--radius);
    box-shadow:
      var(--readout-inset),
      0 1px 0 rgb(255 255 255 / 0.05);
    color: var(--readout-fg);
    white-space: nowrap;
  }
  .readout :global(.clock) {
    color: var(--readout-fg);
    text-shadow: var(--glow);
  }
  .rig {
    align-items: center;
    min-width: 15rem;
  }
  .led {
    align-self: center;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #3a2a1a;
    box-shadow: inset 0 1px 1px rgb(0 0 0 / 0.6);
  }
  button.readout.wsjtx {
    align-items: center;
    cursor: pointer;
    font: inherit;
    color: inherit;
  }
  .wsjtx.bad .led {
    background: #ff5a4a;
    box-shadow: 0 0 6px #e0392a;
  }
  .wsjtx.on .led,
  .rig.on .led {
    background: #6dff9b;
    box-shadow: 0 0 6px #3ddc75;
  }
  .freq {
    font-size: 1.35rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.03em;
    text-shadow: var(--glow);
  }
  .lcd-text {
    font-weight: 700;
    letter-spacing: 0.08em;
    text-shadow: var(--glow);
  }
  .lcd-dim {
    color: var(--readout-dim);
    font-size: 0.8rem;
    letter-spacing: 0.05em;
  }
  /* The radio is transmitting, keyed by anything. */
  .readout .tx {
    padding: 0 5px;
    border-radius: 3px;
    background: var(--bad);
    color: #fff;
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.06em;
  }
  .mode {
    padding: 0 5px;
    border: 1px solid var(--readout-dim);
    border-radius: 2px;
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.06em;
  }
  .hue input {
    -webkit-appearance: none;
    appearance: none;
    width: 92px;
    height: 10px;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: linear-gradient(to right, hsl(0 90% 55%), hsl(60 90% 55%), hsl(120 70% 45%), hsl(180 80% 45%), hsl(240 85% 62%), hsl(300 80% 55%), hsl(360 90% 55%));
    cursor: pointer;
  }
  .hue input::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--fg);
    background: var(--accent);
    box-shadow: 0 0 4px rgb(0 0 0 / 0.6);
  }
  .hue input::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 2px solid var(--fg);
    background: var(--accent);
  }
  .update {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--bg);
    font-weight: 700;
  }
  /* Its own hover: the general one is dark, which hid the dark text. */
  .update:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 85%, white);
    border-color: var(--accent);
    color: var(--bg);
  }
  .update:disabled {
    opacity: 0.75;
  }
  .theme-toggle {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    background: none;
    border-color: transparent;
    box-shadow: none;
    color: var(--muted);
  }
  .theme-toggle:hover:not(:disabled) {
    color: var(--accent);
    background: none;
  }
  /* The menu, in the title bar: compact buttons, then the ticker or a message in what room is left. */
  nav {
    display: flex;
    flex: 1 1 auto;
    gap: 4px;
    align-items: center;
    min-width: 0;
    /* What doesn't fit goes into More ▾ (fitNav), so nothing is drawn under the readouts. */
    overflow: hidden;
    padding-left: 12px;
    border-left: 1px solid var(--border);
  }
  nav > button {
    flex: none;
    font-size: 0.82rem;
    padding: 3px 9px;
    white-space: nowrap;
  }
  /* Your call spotted, in Minimal: the bottom right corner, in the cluster panel's red. */
  .spotted-alert {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 900;
    width: min(24rem, calc(100vw - 32px));
    border: 1px solid #fff;
    border-radius: var(--radius);
    background: linear-gradient(180deg, #d63a1f, #a81c0a);
    color: #fff;
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.45);
  }
  /* The storm watch: blue-black, not the needed spots' red, and above them. */
  .spotted-alert.storm {
    background: linear-gradient(180deg, #2a3f6b, #172645);
    z-index: 901;
  }
  .spotted-alert.storm .sbody {
    cursor: default;
  }
  /* Protecting the station: the warning's buttons. */
  .sguard {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  .sguard button {
    background: rgb(255 255 255 / 0.14);
    color: #fff;
    border: 1px solid rgb(255 255 255 / 0.6);
    padding: 3px 9px;
    font-size: 0.8rem;
  }
  .sguard button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .sguard button:disabled {
    opacity: 0.5;
  }
  .sbad {
    color: #ffc9c0;
    font-weight: 600;
  }
  /* On a phone, under the header: at the foot it covered the call box, just above the keyboard. */
  .spotted-alert.up {
    top: calc(env(safe-area-inset-top, 0px) + 96px);
    bottom: auto;
    right: 50%;
    transform: translateX(50%);
    /* Under a window that's open (About, Settings: theirs is 10), not over what it shows. */
    z-index: 5;
  }
  /* A tablet: over the log, at its top left, not over the side pane's tabs. */
  @media (min-width: 760px) {
    .spotted-alert.up {
      right: auto;
      left: 16px;
      transform: none;
      width: min(24rem, 50vw);
    }
  }
  .spotted-alert .sbody {
    all: unset;
    box-sizing: border-box;
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 8px 28px 8px 10px;
    cursor: pointer;
    font-size: 0.85rem;
  }
  .spotted-alert .sbody:focus-visible {
    outline: 2px solid #fff;
  }
  .spotted-alert .you {
    font-weight: 800;
    letter-spacing: 0.08em;
    font-size: 0.75rem;
  }
  .spotted-alert .muted {
    color: rgb(255 255 255 / 0.8);
  }
  .spotted-alert .sturn {
    margin-top: 6px;
    font-size: 0.8rem;
  }
  .spotted-alert .sclose {
    all: unset;
    position: absolute;
    top: 6px;
    right: 8px;
    cursor: pointer;
  }
  .navspace {
    flex: 1 1 0;
    align-self: stretch;
    min-width: 0;
  }
  .splitter.gone {
    display: none;
  }
  nav > .menubtn.open {
    border-color: var(--accent);
    color: var(--accent);
  }
  .menuveil {
    position: fixed;
    inset: 0;
    z-index: 40;
  }
  .dropmenu {
    position: fixed;
    z-index: 41;
    min-width: 200px;
    max-width: 320px;
    display: flex;
    flex-direction: column;
    padding: 4px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 8px 22px rgb(0 0 0 / 0.4);
  }
  .dropmenu button {
    all: unset;
    padding: 6px 12px;
    border-radius: 4px;
    font-size: 0.88rem;
    cursor: pointer;
    white-space: nowrap;
  }
  .dropmenu button:hover:not(:disabled),
  .dropmenu button:focus-visible {
    background: var(--hover);
  }
  .dropmenu button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .dropmenu hr {
    width: 100%;
    margin: 3px 0;
    border: none;
    border-top: 1px solid var(--border);
  }
  .menunote {
    margin: 4px 12px 6px;
    font-size: 0.8rem;
    color: var(--accent);
    white-space: normal;
  }
  .notice {
    margin-left: auto;
    /* Room enough to be read: the menu's buttons go into More ▾ before a message is squeezed to a sliver. */
    min-width: 8rem;
    flex: 0 1 auto;
    font-size: 0.85rem;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .notice.error {
    color: var(--bad);
  }
  .notice.ticker {
    all: unset;
    margin-left: auto;
    min-width: 8rem;
    flex: 0 1 auto;
    font-size: 0.85rem;
    color: var(--fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
    padding: 2px 8px;
    border-radius: var(--radius);
    animation: tick-in 0.4s ease-out;
  }
  .notice.ticker:hover {
    background: var(--hover);
  }
  .notice.ticker.need {
    color: var(--accent);
    font-weight: 600;
  }
  .ticker .label {
    margin-right: 6px;
    padding: 0 6px;
    border: 1px solid currentColor;
    border-radius: 8px;
    font-size: 0.7rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    opacity: 0.8;
  }
  @keyframes tick-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  main {
    display: grid;
    overflow: hidden;
    /* minmax: a wide log table scrolls instead of pushing the side panel off screen. */
    grid-template-columns: minmax(0, 1fr) 8px 318px;
    column-gap: 4px;
    row-gap: 12px;
    padding: 12px 14px;
    min-height: 0;
  }
  .splitter {
    cursor: col-resize;
    border-radius: 4px;
    touch-action: none;
  }
  .splitter::after {
    content: "";
    display: block;
    width: 2px;
    height: 40px;
    margin: 40vh auto 0;
    border-radius: 1px;
    background: var(--border);
  }
  .splitter:hover,
  .splitter:focus-visible {
    background: var(--hover);
    outline: none;
  }
  .splitter:hover::after,
  .splitter:focus-visible::after {
    background: var(--accent);
  }
  .left {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    min-width: 0;
  }
  .left {
    position: relative;
  }
  .block {
    position: relative;
    flex: none;
    min-width: 0;
  }
  /* The log takes the room the others leave, shared equally with the DX cluster when it's in the middle. */
  .block.log,
  .block.cluster {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* The log and the panels side by side (a contest log, a wide window): both as tall as the room under the entry. */
  .pair {
    flex: 1;
    min-height: 0;
    display: grid;
    gap: 0;
  }
  .pairlog,
  .pairtiles {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pairlog > :global(*) {
    flex: 1;
    min-height: 0;
  }
  .pairtiles > :global(aside) {
    height: 100%;
  }
  /* Beside the log: the DX cluster's column across the top, filling the height that's left, and the other columns
     (Pace, Missing mults, the gauges…) in a row beneath it, each scrolling within when it's taller than the room. With
     the cluster in the side panels instead, the columns take the whole height. */
  .pairtiles > :global(aside.strip) {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 8px;
    overflow: hidden;
  }
  .pairtiles > :global(aside.strip > .col) {
    grid-row: 2;
    max-height: 42vh;
    min-width: 0;
  }
  .pairtiles > :global(aside.strip > .col.wide) {
    grid-row: 1;
    grid-column: 1 / -1;
    max-height: none;
    min-height: 0;
  }
  .pairtiles > :global(aside.strip > .col.wide > [data-tile="cluster"]) {
    flex: 1;
    min-height: 0;
  }
  .pairtiles > :global(aside.strip > .col.wide > [data-tile="cluster"] > section) {
    height: 100%;
    box-sizing: border-box;
  }
  .pairtiles.nocluster > :global(aside.strip) {
    grid-template-rows: minmax(0, 1fr);
  }
  .pairtiles.nocluster > :global(aside.strip > .col) {
    grid-row: 1;
    max-height: none;
  }
  .pairedge {
    cursor: ew-resize;
    border-radius: 4px;
    margin: 0 2px;
  }
  .pairedge:hover {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  /* Its own height, dragged: the log takes the rest. */
  .block.cluster.sized,
  .block.strip.sized {
    flex: none;
  }
  .block.strip.sized > :global(aside) {
    height: 100%;
  }
  .resize-edge {
    position: absolute;
    left: 40px;
    right: 40px;
    bottom: -5px;
    height: 8px;
    cursor: ns-resize;
    z-index: 3;
    border-radius: 4px;
  }
  .resize-edge.top {
    bottom: auto;
    top: -5px;
  }
  .resize-edge:hover {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .block.log > div,
  .block.cluster > div {
    flex: 1;
    min-height: 0;
  }
  /* A non-assisted contest entry: the spots it shows make it assisted. */
  .assist-note {
    margin: 0 0 4px;
    font-size: 0.75rem;
    color: var(--warn);
  }
  .spectrum-panel {
    padding: 8px 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
  }
  /* A handle on each block's top edge, to drag it up or down the column. */
  .grip {
    all: unset;
    position: absolute;
    top: -5px;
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
  .block:hover > .grip,
  .grip:focus-visible,
  .left.moving .grip {
    opacity: 1;
  }
  .grip:hover {
    border-color: var(--accent);
  }
  .left.moving,
  .left.moving :global(*) {
    cursor: grabbing !important;
    user-select: none;
  }
  .block.dragged {
    opacity: 0.45;
  }
  .left > .drop {
    position: absolute;
    left: 0;
    right: 0;
    height: 3px;
    margin-top: -1px;
    border-radius: 2px;
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent);
    pointer-events: none;
    z-index: 3;
  }
  .welcome {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    text-align: center;
    /* A database's full path (an Android one is long) wraps rather than widening the page. */
    overflow-wrap: anywhere;
    padding: 24px;
  }
  .welcome h1 {
    margin: 0 0 4px;
    font-size: inherit;
  }
  .tagline {
    margin: 0 0 8px;
    color: var(--label);
    text-transform: uppercase;
    letter-spacing: 0.14em;
    font-size: 0.85rem;
  }
  .choose {
    width: min(900px, 94vw);
    margin-top: 14px;
    text-align: left;
  }
  .choose h2 {
    margin: 0 0 8px;
    font-size: 1rem;
    text-align: center;
  }
  .reopen {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    margin: 8px 0 2px;
  }
  .reopen .small {
    margin: 0;
    max-width: 34rem;
    text-align: center;
    font-size: 0.8rem;
  }
  .reopen label.check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .actions {
    display: flex;
    gap: 10px;
    margin: 10px 0;
  }
  .muted {
    color: var(--muted);
  }
</style>
