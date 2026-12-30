import { invoke } from "@tauri-apps/api/core";
import { call as remoteCall, remote } from "./remote.svelte";
import { timeZone } from "./timezone.svelte";

export type ExchField = "rst" | "serial" | "number" | "locator" | "text";

export interface CategoryField {
  key: string;
  label: string;
  options: string[];
  default: string;
}

/** One rule for when a contest runs (see `schedule.ts`): a full weekend, the nth weekday or a date of a month, the
 * Saturday nearest a date, every week on a day, or exact dates. */
export interface Schedule {
  month?: number | null;
  weekend?: string | null;
  nth?: string | null;
  day?: string | null;
  near?: number | null;
  date?: number | null;
  weekly?: boolean;
  offset_days?: number;
  /** UTC starts, "HH:MM"; past 24:00 is the next day. */
  at?: string[];
  minutes?: number | null;
  not_first?: boolean;
  /** Exact starts, "YYYY-MM-DD HH:MM" UTC. */
  dates?: string[];
}

export interface ContestDef {
  id: string;
  name: string;
  /** When it runs: empty for logs that aren't contests. */
  schedule?: Schedule[];
  /** For `number_rules = "home"`: the home countries' codes, and what everyone else sends. */
  home?: { label: string; codes: string[]; others_send_itu_zone?: boolean } | null;
  /** How long single operators may be on the air, in minutes, where the rules limit it. */
  max_on_minutes?: number | null;
  /** How long a gap must be to count as off time (30 minutes unless the rules say longer). */
  min_off_minutes?: number | null;
  /** A general (DX) log: no contest period, scoring or dupes. */
  general: boolean;
  /** The operator names it and chooses the exchange. No dupes and no score. */
  generic: boolean;
  cabrillo_name: string;
  /** Where the contest is from, for grouping the list: Worldwide, North America, Asia, Europe, Australia & Oceania. */
  region: string;
  rules_url: string;
  duration_minutes: number;
  default_start_utc: string;
  bands: string[];
  modes: string[];
  mode_groups: Record<string, string>;
  exchange: ExchField[];
  number_label: string;
  number_from: string[];
  /** How the number field is read: a CQ zone, a state or power (ARRL DX), or the Sweepstakes parts. */
  number_rules: NumberRules;
  /** An official list of codes for the number field (e.g. VK Shires), read from the contests folder. */
  number_list: NumberList | null;
  /** Listed codes and what they stand for, e.g. BU4 -> "Bundaberg, Qld". Empty if the list couldn't be read. */
  number_names: Record<string, string>;
  /** Why the list couldn't be read, e.g. the file isn't there yet. */
  number_list_error: string | null;
  serial_per_band: boolean;
  /** When the setup dialog should tick separate serials per band. */
  serial_per_band_when: "never" | "multi_op" | "multi_tx";
  workable: string[];
  blocks: { minutes: number } | null;
  sessions: { start_minute: number; minutes: number }[];
  /** Further kinds of multiplier, counted with `multiplier` (CQ WW: zones and countries). */
  multipliers?: { kind: string; per: string[] }[];
  multiplier: {
    kind: "prefix" | "number";
    per: string[];
    only: string[];
    exclude: string[];
    not_own: boolean;
  } | null;
  rework: {
    kind: "never" | "block" | "interval" | "off";
    minutes: number;
    per: string[];
    new_square_resets: boolean;
  };
  score_groups: { name: string; bands: string[] }[];
  categories: CategoryField[];
  /** Stations that move between areas (e.g. VK Shires rovers), chosen by a category. */
  rover: { category: string; value: string; move_minutes: number } | null;
  scoring: {
    /** How the score is worked out: the points, the points times the multipliers, or that in each block. */
    formula?: "sum_points" | "points_times_mults" | "block_points_times_mults";
    bonus: Bonus[];
    /** Only "fixed" points have `local_time`: a points factor between two local times (e.g. RD's 01:00-06:00 x3). */
    points: { kind: string; local_time?: { from: string; to: string; factor: number } | null };
    /** Points for each QTC, in contests with QTC traffic (WAE). */
    qtc_points?: number;
  };
}

export interface NumberList {
  file: string;
  /** What one code is called, e.g. "shire". */
  item: string;
  /** CQ zones 1-40 are valid too. */
  cq_zones: boolean;
  url: string;
}

/** Whether a log is a rover's, so the code it sends can change as it moves. */
export function isRover(contest: ContestDef, setup: LogSetup): boolean {
  const r = contest.rover;
  return !!r && setup.categories[r.category] === r.value;
}

/**
 * What a number-field code stands for in a contest with a code list: the listed name, "CQ zone N", or "" when it
 * isn't valid. `null` when there's nothing to check against (no list, or it couldn't be read).
 */
export function numberMeaning(contest: ContestDef, code: string): string | null {
  const list = contest.number_list;
  if (!list) return null;
  const c = code.trim().toUpperCase();
  const listed = contest.number_names[c];
  if (listed) return listed;
  if (list.cq_zones && /^\d+$/.test(c) && +c >= 1 && +c <= 40) return `CQ zone ${+c}`;
  return Object.keys(contest.number_names).length ? "" : null;
}

/**
 * Listed codes whose code or name matches what's been typed, best first:
 * codes starting with it, then names starting with it, then names with a later
 * word starting with it, then names containing it. "BU" finds BU4 Bundaberg; "bunda" and "berg" find it too.
 * Nothing once a listed code has been typed in full.
 */
export function codeMatches(contest: ContestDef, typed: string, limit = 8): [string, string][] {
  const q = typed.trim().toUpperCase();
  if (!q || contest.number_names[q]) return [];
  const ranked: [number, string, string][] = [];
  for (const [code, name] of Object.entries(contest.number_names)) {
    const n = name.toUpperCase();
    const rank = code.startsWith(q)
      ? 0
      : n.startsWith(q)
        ? 1
        : n.includes(" " + q)
          ? 2
          : n.includes(q)
            ? 3
            : -1;
    if (rank >= 0) ranked.push([rank, code, name]);
  }
  ranked.sort((a, b) => a[0] - b[0] || a[2].localeCompare(b[2]));
  return ranked.slice(0, limit).map(([, code, name]) => [code, name]);
}

export interface Bonus {
  category: string;
  value: string;
  factor: number;
  per_band: boolean;
  label: string;
}

export interface Station {
  callsign: string;
  operators: string;
  name: string;
  email: string;
  address: string;
  city: string;
  state: string;
  postcode: string;
  country: string;
  club: string;
  locator: string;
}

export interface LogSetup {
  contest_id: string;
  start: string;
  station: Station;
  sent_number: string;
  serial_per_band: boolean;
  utc_offset_minutes: number;
  location: string;
  categories: Record<string, string>;
  bonus_bands: Record<string, string[]>;
  soapbox: string;
  /** Choices for a generic contest. */
  generic: GenericOptions;
}

export interface GenericOptions {
  name: string;
  duration_minutes: number;
  bands: string[];
  /** "serial", "locator", "text", or "" for none. */
  cipher: string;
  cipher_label: string;
  include_rst: boolean;
}

export interface Qso {
  id: number;
  time: string;
  call: string;
  band: string;
  mode: string;
  freq_khz: number | null;
  sent_rst: string;
  sent_nr: string;
  sent_locator: string;
  rcvd_rst: string;
  rcvd_nr: string;
  rcvd_locator: string;
  operator: string;
  sent_exch: string;
  rcvd_exch: string;
  name: string;
  qth: string;
  comment: string;
  /** ADIF QSL status: Y, N, R (requested), Q (queued), I (ignore) or "". */
  qsl_sent: string;
  qsl_rcvd: string;
  lotw_sent: string;
  lotw_rcvd: string;
  eqsl_sent: string;
  eqsl_rcvd: string;
}

/** A current DXCC entity, from the country file. */
export interface DxccEntity {
  dxcc: number;
  name: string;
  prefix: string;
  cont: string;
}

/** The country a station is in, from the country file. */
export interface Country {
  dxcc: number;
  country: string;
  cont: string;
  cqz: number;
  ituz: number;
}

export interface QsoResult {
  dupe: boolean;
  invalid: string | null;
  warning: string | null;
  points: number;
  new_mult: boolean;
  mult: string;
  distance_km: number | null;
  next_ok: string | null;
  rework_at: string | null;
}

/** In general logs, rows carry the station's country and whether it's the first contact with it. */
export type QsoRow = Qso &
  QsoResult &
  Partial<Country> & {
    new_dxcc: boolean;
    /** Confirmed by LoTW, a QSL card or QRZ Logbook (worked out by the backend). */
    confirmed: boolean;
    /** Sent to Club Log. */
    clublog_sent: boolean;
    /** In the QRZ Logbook. */
    qrz_sent: boolean;
    /** Confirmed in the QRZ Logbook. */
    qrz_confirmed: boolean;
    /** Set for a QTC (WAE), which reports earlier contacts instead of being one. */
    qtc?: QtcView;
    /** For awards: the station's US state or Canadian province, and IOTA reference, where the contact has them. */
    state?: string;
    iota?: string;
    /** The other station's park(s), POTA's and WWFF's, where the contact has them (a hunter's). */
    park?: string;
    /** The other station's summit, where the contact has one (a chaser's). */
    summit?: string;
    /** eQSL says the station that sent its eQSL is Authenticity Guaranteed. */
    eqsl_ag?: boolean;
    /** On a field logger: the other field logger that logged it (shared in the field): counted here, not changed. */
    from_device?: string;
  };

/**
 * Values the backend leaves out of a row when they're empty or default, to keep
 * a long log small to send; `fillRow` puts them back.
 */
const ROW_DEFAULTS = {
  freq_khz: null,
  sent_nr: "",
  sent_locator: "",
  rcvd_nr: "",
  rcvd_locator: "",
  operator: "",
  sent_exch: "",
  rcvd_exch: "",
  name: "",
  qth: "",
  comment: "",
  qsl_sent: "",
  qsl_rcvd: "",
  lotw_sent: "",
  lotw_rcvd: "",
  eqsl_sent: "",
  eqsl_rcvd: "",
  new_dxcc: false,
  confirmed: false,
  clublog_sent: false,
  qrz_sent: false,
  qrz_confirmed: false,
} as const;

const RESULT_DEFAULTS: QsoResult = {
  dupe: false,
  invalid: null,
  warning: null,
  points: 0,
  new_mult: false,
  mult: "",
  distance_km: null,
  next_ok: null,
  rework_at: null,
};

/** A QTC (WAE) row: what it reports. Contacts have none. */
export interface QtcView {
  /** "S" for one sent, "R" for one received. */
  direction: string;
  /** Like "39/2": the 39th series, with two QTCs in it. */
  series: string;
  /** When the reported contact was made, HHMM. */
  time: string;
  /** The reported contact's call, and the serial number it sent. */
  call: string;
  serial: string;
}

/** A row's contact, as it's saved: its own fields only, not what the screen adds (dupe, points, country...). */
export function qsoOf(r: QsoRow): Qso {
  return {
    id: r.id,
    time: r.time,
    call: r.call,
    band: r.band,
    mode: r.mode,
    freq_khz: r.freq_khz,
    sent_rst: r.sent_rst,
    sent_nr: r.sent_nr,
    sent_locator: r.sent_locator,
    rcvd_rst: r.rcvd_rst,
    rcvd_nr: r.rcvd_nr,
    rcvd_locator: r.rcvd_locator,
    operator: r.operator,
    sent_exch: r.sent_exch,
    rcvd_exch: r.rcvd_exch,
    name: r.name,
    qth: r.qth,
    comment: r.comment,
    qsl_sent: r.qsl_sent,
    qsl_rcvd: r.qsl_rcvd,
    lotw_sent: r.lotw_sent,
    lotw_rcvd: r.lotw_rcvd,
    eqsl_sent: r.eqsl_sent,
    eqsl_rcvd: r.eqsl_rcvd,
  };
}

export function fillRow(r: Partial<QsoRow>): QsoRow {
  return { ...ROW_DEFAULTS, ...RESULT_DEFAULTS, ...r } as QsoRow;
}

export function fillView(v: LogView): LogView {
  return { ...v, qsos: v.qsos.map(fillRow) };
}

/** Logging a contact: the new row to add at the end, or the whole log. */
export type Logged =
  | { kind: "row"; row: QsoRow }
  | { kind: "delta"; rows: QsoRow[]; score: Score }
  | { kind: "view"; view: LogView };

/** Editing or deleting a contact: the rows that changed (and any removed), or the whole log. */
export type Changed =
  | { kind: "rows"; rows: QsoRow[]; removed: number | null; score?: Score }
  | { kind: "view"; view: LogView };

/** Joined to another computer's log, the log commands go to it; otherwise they run here. */
function routed<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  // Not just "connected": while it rejoins, a contact must fail rather than go into this computer's own log.
  return remote.status === "connected" || remote.status === "reconnecting" ? remoteCall<T>(cmd, args ?? {}) : invoke<T>(cmd, args);
}

export function fillChanged(c: Changed): Changed {
  return c.kind === "rows" ? { ...c, rows: c.rows.map(fillRow) } : { kind: "view", view: fillView(c.view) };
}

/** The log with `change` applied: changed rows replaced in place, a deleted one removed. */
export function applyChange(view: LogView, change: Changed): LogView {
  if (change.kind === "view") return change.view;
  const changed = new Map(change.rows.map((r) => [r.id, r]));
  const qsos = view.qsos.filter((q) => q.id !== change.removed).map((q) => changed.get(q.id) ?? q);
  // A contact that's new comes at the end, where the newest one belongs.
  const have = new Set(qsos.map((q) => q.id));
  for (const r of change.rows) if (!have.has(r.id)) qsos.push(r);
  return { ...view, qsos, ...(change.score ? { score: change.score } : {}) };
}

export interface GroupScore {
  name: string;
  qsos: number;
  points: number;
  mults: number;
  score: number;
}

export interface Score {
  groups: GroupScore[];
  total: number;
  qsos: number;
  dupes: number;
  invalid: number;
  by_band: [string, number][];
  /** QTCs sent or received, in contests with QTC traffic (WAE). */
  qtcs?: number;
}

/** A log in the operator's database, as the chooser lists it. */
export interface LogInfo {
  id: number;
  name: string;
  /** The contest or log type, e.g. "general". */
  contest_id: string;
  station: string;
  /** Contacts in it. */
  qsos: number;
  created: string;
  /** When it was last opened. */
  opened: string | null;
  /** Pinned to the top of the list. */
  pinned?: boolean;
}

/** What the start screen and the log chooser need: the open database and its logs. */
export interface DatabaseState {
  /** The open database, if any. */
  path: string | null;
  /** Its logs, most recently used first. */
  logs: LogInfo[];
  /** Where a first database goes, in Documents. */
  default_path: string;
  /** The database used last time, offered for opening. */
  last_path: string | null;
  /** A single-log file from before databases, offered for importing. */
  previous_log: string | null;
}

/** An N1MM+ database imported: a log for each contest in it that QSOXchange has. */
export interface ImportedN1mm {
  logs: { id: number; name: string; contest: string; summary: ImportSummary }[];
  skipped: string[];
  database: DatabaseState;
}

export interface ImportedAdif extends Imported {
  contest: string;
  summary: ImportSummary;
}

export interface Imported {
  id: number;
  name: string;
  database: DatabaseState;
}

export interface LogView {
  /** Which log it is: the database and the log's number in it. */
  path: string;
  /** The log's name in the database. */
  name: string;
  setup: LogSetup;
  contest: ContestDef;
  qsos: QsoRow[];
  score: Score;
}

export interface QsoInput {
  time: string | null;
  call: string;
  band: string;
  mode: string;
  freq_khz: number | null;
  sent_rst: string;
  rcvd_rst: string;
  rcvd_nr: string;
  sent_exch: string;
  rcvd_exch: string;
  rcvd_locator: string;
  name: string;
  qth: string;
  comment: string;
  /** Logged while running (the keyer's Run set), not S&P: not spotted on the SDR's band display. */
  run?: boolean;
  /** For awards: the station's state or province and IOTA reference, from a QRZ.com lookup. */
  state?: string;
  iota?: string;
  /** The other station's park(s), from a park spot clicked: kept for hunting awards. */
  park?: string;
  /** Who made it, picked at the entry line in a multi-operator log. */
  operator?: string;
  /** The power it was made with, in watts: kept as TX_PWR. */
  power?: string;
}

/** A contact's state, IOTA reference, park(s) and summit as typed in the edit window: blank clears one. */
export interface PlaceEdit {
  state: string;
  iota: string;
  park: string;
  summit: string;
}

/** Whether a country has been worked before (on a band, in a mode class). */
export type Need = "new" | "worked" | "confirmed";

export interface DxCheck {
  country: Country;
  any: Need;
  band: Need;
  mode: Need;
  /** The country on each band and mode class it has been worked on. */
  slots: { band: string; class: "PH" | "CW" | "DG"; need: Need }[];
}

/** A country's name and middle, for gray line: latitude north, longitude east. */
export interface Place {
  country: string;
  lat: number;
  lon: number;
}

/** One kind of contest multiplier, on one band or mode where it counts so: the ones still to work. */
/** One of the contest's multipliers, for one contact (Debug mults): what it gave, and whether new or first had by which
 * contact (its ID). */
export interface MultStep {
  kind: string;
  /** "per band", or "" for once in the contest. */
  per: string;
  value: string | null;
  first: number | null;
}

export interface MissingMults {
  /** "CQ zones", "Countries", "Shires". */
  name: string;
  band: string | null;
  mode: string | null;
  worked: number;
  total: number;
  /** Each still to work: its value as the log shows it ("Zone 5"), and its name where it has one. */
  missing: [string, string][];
}

/** A log of a contest, as it went: [minutes since the start, contacts, multipliers, score] after each. */
export interface ContestRun {
  log_id: number;
  name: string;
  start: string;
  /** The log being written now. */
  current: boolean;
  points: [number, number, number, number][];
}

/** What a spotted station would be worth in the open contest, by its rules (the band spectrum's contest view). */
export interface SpotStatus {
  dupe: boolean;
  /** The contest wouldn't count it at all. */
  invalid: boolean;
  new_mult: boolean;
  /** The multiplier it counts toward, when a spot is enough to tell. */
  mult: string;
  points: number;
}

export interface CheckResult {
  result: QsoResult;
  sent_nr: string;
  known_locator: string | null;
  known_exch: string | null;
  known_name: string | null;
  dx: DxCheck | null;
  /** Where the call's country is, in any log. */
  place: Place | null;
  previous: QsoRow[];
  /** In general logs: where this call was worked in the database's other logs. */
  elsewhere: { band: string; class: "PH" | "CW" | "DG"; need: Need }[];
  /** Your note about this station, kept in the database (any log). */
  call_note?: string | null;
}

/** A contest's list of exchange codes, e.g. the WIA's Shire.db3. */
export interface CodeListStatus {
  file: string;
  item: string;
  url: string;
  count: number;
  path: string;
  updated: string | null;
  error: string | null;
  contests: string[];
}

export interface CtyStatus {
  count: number;
  path: string;
  updated: string | null;
}

/** A contact that can go into a QTC. */
/** Whether this computer is sharing its log, and with whom. */
export interface ShareStatus {
  running: boolean;
  port: number;
  /** Where the others can reach it: this computer's address and the port. */
  addresses: string[];
  operators: string[];
}

export interface QtcCandidate {
  id: number;
  /** HHMM. */
  time: string;
  call: string;
  /** The serial number the other station sent. */
  serial: string;
  band: string;
}

/** What can be sent to one station as QTCs. */
export interface QtcOffer {
  /** The number the next series will have. */
  series: number;
  /** How many more QTCs the station can be sent (ten in all). */
  allowance: number;
  eligible: QtcCandidate[];
}

export interface ImportSummary {
  imported: number;
  duplicates: number;
  out_of_range: number;
  not_in_contest: number;
  unreadable: number;
}

/** A device paired with this computer, which hands its contacts here. */
export interface PairedDevice {
  id: string;
  name: string;
  paired: string;
  /** When it was unpaired: its hand-offs are refused from then on. */
  unpaired: string | null;
}

/** This computer's part in logging on other devices. */
export interface DeviceStatus {
  /** This database's own ID: the start of every record ID made here. */
  this_id: string;
  /** The desktop this computer hands its contacts to, if it's paired as a remote. */
  paired_with: { device_name: string; desktop_name: string; paired: string; address: string } | null;
  /** The devices paired with this computer, if it's the desktop. */
  devices: PairedDevice[];
  /** Set when pairing as a field logger just gave this computer its own DX cluster name (KQ4WLR-1). */
  cluster_login?: string;
}

/** Where a hand-off's contacts go, the first time its log arrives. */
export type HandoffInto = { kind: "new_log" } | { kind: "log"; id: number };

/** A hand-off file, checked: from a paired device, signed and unchanged. */
export interface HandoffPreview {
  device_id: string;
  device_name: string;
  log_uid: string;
  log_name: string;
  /** The log its contacts went into before, if they have: they go there again. */
  log_id: number | null;
  log_name_here: string | null;
  contacts: number;
}

export interface HandoffResult {
  log_id: number;
  added: number;
  /** Contacts it had already, not added again. */
  repeats: number;
  /** The open log, if the contacts went into it. */
  view: LogView | null;
}

/** The main logger's listening for its field loggers. */
export interface ListenStatus {
  on: boolean;
  /** The name field loggers find it by. */
  name: string;
  /** The one port it listens on, TCP and UDP: 7374 unless chosen otherwise. */
  port: number;
  /** Its addresses on the network, to type on a field logger if finding it doesn't work. */
  addresses: string[];
}

/** One step of checking the connection to the main logger. `ok` is null for a note rather than a test. */
export interface ConnectionStep {
  step: string;
  ok: boolean | null;
  detail: string;
}

/** One hand-off sent from or received on this computer. */
export interface HandoffHistoryEntry {
  at: string;
  /** Sent from here (a field logger), or received here (the main logger). */
  sent: boolean;
  /** Over the network, or as a file. */
  network: boolean;
  /** The computer at the other end. */
  other: string;
  log_name: string;
  contacts: number | null;
  added: number | null;
  repeats: number | null;
  /** Why it didn't go, if it didn't. */
  problem: string;
}

/** A main logger that answered on the network. */
export interface FoundLogger {
  name: string;
  address: string;
}

/** A field logger asking the main logger to pair: the code its screen shows too. */
export interface PairRequest {
  id: number;
  device_name: string;
  code: string;
}

/** A hand-off a field logger sent over the network, taken. */
export interface HandoffReceived {
  device_name: string;
  log_id: number;
  log_name: string;
  added: number;
  repeats: number;
  new_log: boolean;
  view: LogView | null;
}

export const PAIR_REQUEST_EVENT = "handoff-pair-request";
export const PAIR_CLOSED_EVENT = "handoff-pair-closed";
export const HANDOFF_RECEIVED_EVENT = "handoff-received";
/** Newer lists (parks, country file, MASTER.SCP) came from the other computer, by name. */
export const HANDOFF_LISTS_EVENT = "handoff-lists";

export interface ImportResult {
  summary: ImportSummary;
  view: LogView;
}

export type RigKind = "none" | "hamlib" | "rigctld" | "flrig" | "tci" | "flex" | "ic705" | "icom_usb" | "yaesu_usb";

export interface FlexRadio {
  ip: string;
  port: number;
  model: string;
  nickname: string;
  callsign: string;
  serial: string;
}

export interface RigConfig {
  kind: RigKind;
  host: string;
  port: number;
  poll_ms: number;
  spots: boolean;
  model: number;
  serial_port: string;
  baud: number;
  rigctld_args: string;
  /** Hamlib: run rigctld on `share_port` (this computer only), so WSJT-X or JTDX can use the radio too. */
  share: boolean;
  share_port: number;
  /** IC-705 over Bluetooth (the Android app): the radio's Bluetooth address, and its name as found. */
  ble_address: string;
  ble_name: string;
  /** An Icom on USB (the Android app): the USB device ("10c4:ea60") and its name as found, the radio's model, and its
   * CI-V address (the IC-7100's is 0x88). Its baud rate is `baud` (0: 19200). */
  usb_device?: string;
  usb_name?: string;
  icom_model?: string;
  civ_address?: number;
  /** A Yaesu on USB: its model, for what's said of it. */
  yaesu_model?: string;
}

/** A USB serial device plugged into the phone. */
export interface UsbDevice {
  id: string;
  name: string;
}

/** A radio found over Bluetooth. */
export interface BleRadio {
  address: string;
  name: string;
}

export type RotatorKind = "none" | "hamlib" | "rotctld" | "pst_rotator";

/** The antenna rotator: Hamlib (a controller on a serial port), a rotctld already running, or PstRotator. */
export interface RotatorConfig {
  kind: RotatorKind;
  host: string;
  port: number;
  model: number;
  serial_port: string;
  baud: number;
  rotctld_args: string;
  poll_ms: number;
}

export interface RotatorStatus {
  /** A rotator is set up, connected or not. */
  set_up: boolean;
  connected: boolean;
  /** Where it points, degrees from north. */
  azimuth: number | null;
  /** The same as the controller counts it: past 360 or below 0 where it can. */
  raw_azimuth: number | null;
  elevation: number | null;
  /** Where it was last sent, until it gets there or is stopped. */
  target: number | null;
  error: string | null;
}

export type AntennaKind = "none" | "ultrabeam" | "steppir";

/** What's done to protect the station when a storm comes: nothing, a button on the warning, or by itself. */
export type ProtectAct = "off" | "ask" | "auto";
/** TP-Link Tapo smart plugs the station's power comes through, and the Tapo account they sign in with. */
export interface PlugConfig {
  act: ProtectAct;
  /** Their addresses on the network, separated by commas. */
  addresses: string;
  username: string;
  password: string;
}
/** A 4O3A Antenna Genius: its address, the radio ports disconnected, and the antenna port they go to (0: none). */
export interface GeniusConfig {
  act: ProtectAct;
  /** Which switch: a 4O3A Antenna Genius, or an UltimaRF. */
  kind: "genius" | "ultima";
  /** What it's called here: blank for its kind. */
  name: string;
  address: string;
  port_a: boolean;
  port_b: boolean;
  antenna: number;
  /** The UltimaRF's port switched to in a storm, 1 to 4 (0: not chosen): it can't leave them all disconnected. */
  storm_port: number;
}
export interface ProtectConfig {
  plug: PlugConfig;
  /** The one antenna switch there was before there could be several: moved into `switches`. */
  genius: GeniusConfig;
  /** The antenna switches, each disconnected in a storm. */
  switches: GeniusConfig[];
  /** What's done with them when a storm comes. */
  antennas_act: ProtectAct;
  /** Done by itself when a thunderstorm is due within this many minutes (or lightning is seen). */
  within_minutes: number;
}
export const PROTECT_DEFAULTS: ProtectConfig = {
  plug: { act: "off", addresses: "", username: "", password: "" },
  genius: { act: "off", kind: "genius", name: "", address: "", port_a: true, port_b: true, antenna: 0, storm_port: 0 },
  switches: [],
  antennas_act: "off",
  within_minutes: 30,
};
/** What an Antenna Genius says: its firmware, antennas, and radio ports (1 is A, 2 is B). */
export interface GeniusReading {
  version: string;
  antennas: { id: number; name: string }[];
  ports: { port: number; auto: boolean; rxant: number; txant: number; tx: boolean }[];
}

/** An antenna controller: an UltraBeam RCU-06, or a SteppIR SDA 100 or SDA 2000, on a USB or serial port. */
export interface AntennaConfig {
  kind: AntennaKind;
  serial_port: string;
  /** SteppIR: the baud rate set in the controller. */
  baud: number;
  /** Tune the antenna to the radio's frequency when the radio settles on a new one. */
  follow: boolean;
  /** How far (kHz) the radio must move from where the antenna is tuned before it follows. */
  step_khz: number;
  /** The range the antenna is tuned within, in MHz (0 for no limit): following stays inside it, Tune refuses outside it. */
  min_mhz?: number;
  max_mhz?: number;
}

/** 0 normal, 1 turned round (180°), 2 both ways, 3 ¾ wave (a SteppIR vertical). */
export type AntennaDirection = 0 | 1 | 2 | 3;

export interface AntennaStatus {
  /** A controller is set up, connected or not. */
  set_up: boolean;
  connected: boolean;
  firmware: string | null;
  /** Where the antenna is tuned, in kHz; 0 when retracted. */
  freq_khz: number | null;
  direction: AntennaDirection | null;
  moving: boolean;
  /** How far through a move, 0 to 100. */
  progress: number | null;
  min_mhz: number | null;
  max_mhz: number | null;
  /** The controller is switched off (its own Off), or in one of its setup screens. */
  off: boolean;
  busy_setup: boolean;
  /** SteppIR: whether it takes frequency changes; off after its elements are retracted, until it's next tuned. */
  tracking: boolean | null;
  error: string | null;
}

export interface RigModel {
  id: number;
  mfg: string;
  model: string;
}

export interface SerialPort {
  path: string;
  label: string;
}

export interface RigStatus {
  connected: boolean;
  freq_hz: number | null;
  band: string | null;
  mode: string | null;
  rig_mode: string | null;
  /** The radio is transmitting (keyed by anything), or null if it can't say. */
  transmitting?: boolean | null;
  error: string | null;
}

/** A voice keyer message: its label and its .wav file. */
export interface KeyerMessage {
  label: string;
  /** A name in the voice folder, or a full path; empty when not recorded yet. */
  file: string;
}

export interface KeyerConfig {
  /** Sound output that feeds the radio; empty uses the system default. */
  output: string;
  /** Microphone to record from; empty uses the system default. */
  input: string;
  /** Key the radio through its connection; otherwise rely on its VOX. */
  ptt: boolean;
  ptt_delay_ms: number;
  /** The messages' level as they play, in dB (-12 to +12). */
  level_db?: number;
  /** Pause between the end of one CQ and the next when repeating. */
  repeat_ms: number;
  /** Run and S&P messages, F1 to F12. */
  run: KeyerMessage[];
  sp: KeyerMessage[];
  /** The CW messages, sent in CW instead of the recordings. */
  cw: CwConfig;
  /** ESM, "Enter sends messages" (Ctrl+M), as in N1MM+: on or off in CW and in phone, each on its own. */
  esm_cw?: boolean;
  esm_phone?: boolean;
}

/** A CW keyer message: its label and its text, with macros (see `expandCw`). */
export interface CwMessage {
  label: string;
  text: string;
}

/** Where CW is made: the radio's own keyer, or a K1EL WinKeyer on a serial port. */
export type CwMethod = "radio" | "winkeyer";

import type { CutNumbers, LeadingZeros } from "./cw";
export { cwNumber, expandCw, type CutNumbers, type CwMacros, type LeadingZeros } from "./cw";

export interface CwConfig {
  method: CwMethod;
  /** The WinKeyer's serial port. */
  port: string;
  wpm: number;
  leading_zeros?: LeadingZeros;
  cut_numbers?: CutNumbers;
  run: CwMessage[];
  sp: CwMessage[];
}

export const CW_MIN_WPM = 5;
export const CW_MAX_WPM = 60;

/** What a CW key is called in the keyer's status, e.g. "cw-run-F1". */
export function cwKeyId(set: KeySet, key: number): string {
  return `cw-${set}-F${key + 1}`;
}

export interface KeyerStatus {
  playing: string | null;
  recording: string | null;
  /** The file that just finished playing on its own, for CQ repeat. */
  finished: string | null;
  error: string | null;
}

export interface KeyerInfo {
  devices: { outputs: string[]; inputs: string[] };
  voice_dir: string;
  status: KeyerStatus;
}

/** What the number field holds, for contests whose exchange has a fixed shape. */
export type NumberRules = "plain" | "cq_zone" | "arrl_dx" | "sweepstakes" | "jidx" | "age" | "cq160" | "iaru" | "arrl10" | "field_day" | "cwt" | "iota" | "yudx" | "pota" | "sota" | "cq_ww_rtty" | "home" | "naqp" | "alara" | "name";

/** A POTA park or WWFF reference: what and where it is. */
export interface ParkInfo {
  reference: string;
  program: "POTA" | "WWFF" | "AUSPARKS" | "SIOTA";
  name: string;
  /** "National Park", where the program says. */
  kind: string;
  /** The state or region. */
  location: string;
  latitude: number | null;
  longitude: number | null;
  grid: string;
  website: string;
}

/** A SOTA summit, from SOTA's list. */
export interface SummitInfo {
  reference: string;
  name: string;
  association: string;
  region: string;
  altitude_m: number;
  points: number;
  latitude: number;
  longitude: number;
}

/** The map kept for a park: OpenStreetMap tiles (base64 PNG) in a 3 × 3, and where the park is (0 to 1). */
export interface ParkMap {
  tiles: { col: number; row: number; png: string }[];
  x: number;
  y: number;
  /** The map's top left corner in world pixels at `zoom`: to put anywhere else on it. */
  left: number;
  top: number;
  zoom: number;
}

/** An activator on the air now, from POTA's or ParksnPeaks' spots. */
export interface ParkSpot {
  activator: string;
  reference: string;
  program: "POTA" | "WWFF" | "AUSPARKS" | "SIOTA" | "SOTA";
  park_name: string;
  freq_khz: number;
  mode: string;
  /** UTC, ISO 8601. */
  time: string;
  spotter: string;
  comments: string;
  source: string;
}

/** A POTA upload file written: its name, park, UTC day (YYYY-MM-DD) and how many contacts. */
export interface PotaFile {
  name: string;
  program: "POTA" | "WWFF";
  park: string;
  day: string;
  contacts: number;
}

export type KeySet = "run" | "sp";

/** The file a key records to in the voice folder, e.g. "run-F1.wav". */
export function recordingName(set: KeySet, key: number): string {
  return `${set}-F${key + 1}.wav`;
}

export const KEYER_STATUS_EVENT = "keyer-status";
export const KEYER_LEVEL_EVENT = "keyer-level";

export interface QrzConfig {
  enabled: boolean;
  username: string;
  password: string;
  /** From the QRZ Logbook's settings page, for fetching confirmations. */
  logbook_key: string;
  /** Send each contact to the QRZ Logbook as it's logged. */
  realtime: boolean;
  /** HamQTH lookups (free with an account): on their own, or after QRZ.com's for what it didn't find. */
  hamqth?: boolean;
  hamqth_username?: string;
  hamqth_password?: string;
}

export interface QrzInfo {
  call: string;
  name: string;
  city: string;
  state: string;
  country: string;
  grid: string;
  email: string;
  lat: number | null;
  lon: number | null;
}

export interface ScpStatus {
  count: number;
  path: string;
  updated: string | null;
}

export interface ScpMatches {
  exact: boolean;
  partial: string[];
  near: string[];
}

export interface ClubLogConfig {
  /** Send each contact to Club Log as it's logged. */
  realtime: boolean;
  /** An API token from Club Log's Settings, on the API tab: it starts cl_. */
  token: string;
  /** The callsign of the log on Club Log, which has to be on the token's account. */
  callsign: string;
}

export interface MergeSummary {
  confirmed: number;
  updated: number;
  already: number;
  unmatched: number;
  /** Contacts newly marked as on Club Log, from Club Log's own list. */
  on_clublog: number;
  /** Contacts newly marked as in the QRZ Logbook, from the logbook's own list. */
  on_qrz: number;
  /** Contacts newly confirmed by eQSL, and of those, by an Authenticity Guaranteed station. */
  eqsl: number;
  eqsl_ag: number;
  /** Only confirmations since this day (YYYY-MM-DD) were fetched; empty when all were. */
  since: string;
  /** Contacts the online log couldn't send (a fault on its side), stepped past so the rest came in. */
  skipped: number;
  /** Anything else to say: the online log stopped partway, say. */
  note: string;
}

export interface SyncResult {
  summary: MergeSummary;
  view: LogView;
}

/** A contact couldn't be sent to Club Log as it was logged. */
export const CLUBLOG_ERROR_EVENT = "clublog-error";
/** Contacts (their ids) just sent to Club Log. */
export const CLUBLOG_SENT_EVENT = "clublog-sent";
/** Contacts (ids) sent to the QRZ Logbook, or uploaded to LoTW, as they were logged. */
export const QRZ_SENT_EVENT = "qrz-sent";
export const LOTW_SENT_EVENT = "lotw-sent";
export const EQSL_SENT_EVENT = "eqsl-sent";
/** How far a QRZ Logbook upload has got: [sent so far, all to send]. */
export const UPLOAD_PROGRESS_EVENT = "upload-progress";
/** What a fetch of confirmations is doing now: [source, text], source being lotw, clublog or qrz. */
export const CONFIRM_PROGRESS_EVENT = "confirm-progress";

/** One service's part in fetching confirmations from the log's button. */
export interface FetchStep {
  source: "lotw" | "clublog" | "qrz" | "eqsl";
  name: string;
  /** Waiting its turn, under way, done, failed, or not set up (skipped). */
  state: "wait" | "busy" | "ok" | "bad" | "skip";
  text: string;
  /** When it started and finished (ms), for how long it took. */
  started?: number;
  ended?: number;
}

export interface ChatConfig {
  enabled: boolean;
  /** The chat server's WebSocket address, e.g. wss://chat.example.org/ws. */
  server: string;
  /** A notification of a message from someone else, when it may not have been seen. */
  notify: boolean;
  /** A soft ping for a message from someone else while QSOXchange isn't in front. */
  ping: boolean;
  /** Open the chat in its own window when QSOXchange starts. */
  pop_out: boolean;
}

/** A message on the chat server. */
/** The chat server used when none is set (as the app's settings have it). */
export const DEFAULT_CHAT_SERVER = "wss://chat.vk2yi.com/ws";

/** Something that happened to a connection (Settings › Connections). */
export interface ConnectionEntry {
  time: string;
  /** "cluster", "rbn", "psk" or "chat". */
  service: string;
  ok: boolean;
  text: string;
}

/** Something the Cabrillo check found: `qso` (from 1) and `call` when it's about a contact. */
export interface CabrilloFinding {
  level: "error" | "warning";
  text: string;
  qso?: number;
  call?: string;
}

export interface ChatMessage {
  id: number;
  room: string;
  call: string;
  text: string;
  /** Unix time, milliseconds. */
  time: number;
  /** A private message's other station (`room` is then "@"). */
  to?: string;
}

export interface Settings {
  station: Station;
  rig: RigConfig;
  rotator: RotatorConfig;
  antenna: AntennaConfig;
  /** The station's power and antennas, switched off and disconnected when a storm comes. */
  protect?: ProtectConfig;
  keyer: KeyerConfig;
  qrz: QrzConfig;
  cluster: ClusterConfig;
  clublog: ClubLogConfig;
  chat: ChatConfig;
  wsjtx: WsjtxConfig;
  backup: BackupConfig;
  lotw: LotwConfig;
  eqsl: EqslConfig;
  /** ParksnPeaks: your user ID (callsign) and API key, for spotting yourself on a VKFF activation. */
  pnp: { user_id: string; api_key: string };
  /** pota.app's login, for uploading an activation (switched off until POTA approves). */
  pota: PotaConfig;
  /** Look for a new version when QSOXchange starts. */
  check_updates: boolean;
  /** The first-launch setup guide has been gone through or skipped. */
  welcome_done: boolean;
  /** Open the last database when QSOXchange starts; null is the platform's way (not on macOS). */
  open_database: boolean | null;
  last_log: string | null;
}

/** Contacts logged in WSJT-X (or JTDX), logged here too. */
export interface WsjtxConfig {
  enabled: boolean;
  /** Where WSJT-X sends (its UDP Server): 127.0.0.1, or a multicast group such as 224.0.0.1. */
  address: string;
  port: number;
  /** Also hear WSJT-X's logged-contact ADIF broadcast (its Secondary UDP Server), by UDP and TCP. */
  adif_enabled: boolean;
  adif_port: number;
}

export interface WsjtxStatus {
  listening: boolean;
  /** The program last heard from, e.g. "WSJT-X" or "JTDX". */
  program: string | null;
  error: string | null;
  adif_listening: boolean;
  adif_error: string | null;
  /** When anything was last heard from WSJT-X, Unix ms. */
  last_heard: number | null;
}

/** A station WSJT-X decoded. */
export interface WsjtxDecode {
  call: string;
  band: string;
  mode: string;
  grid: string;
  snr: number;
  dxcc: number | null;
  country: string | null;
  cont: string | null;
  cqz: number | null;
}

export const WSJTX_DECODE_EVENT = "wsjtx-decode";

/** The station chosen in WSJT-X or JTDX to work next (a call clicked there), when it changes; an empty call: none now. */
export interface WsjtxDxCall {
  program: string;
  call: string;
  grid: string;
}
export const WSJTX_DX_CALL_EVENT = "wsjtx-dx-call";

/** A contact WSJT-X logged. */
export interface WsjtxQso {
  time: string;
  call: string;
  band: string;
  /** As a general log keeps it, e.g. "FT8". */
  mode: string;
  /** As a contest log keeps it, e.g. "DG". */
  contest_mode: string;
  freq_khz: number | null;
  sent_rst: string;
  rcvd_rst: string;
  locator: string;
  name: string;
  comment: string;
  sent_exch: string;
  rcvd_exch: string;
  rcvd_nr: string;
  program: string;
}

export const WSJTX_QSO_EVENT = "wsjtx-qso";
export const WSJTX_STATUS_EVENT = "wsjtx-status";

/** ARRL Logbook of The World. */
/** pota.app's login: the email (or callsign) and password you sign in there with. */
export type PotaConfig = { username: string; password: string };
/** An upload to pota.app, and what became of it. */
export type PotaJob = { reference: string; park: string; submitted: string; status: "Waiting" | "Processing" | "Done" | "Duplicate" | "Failed"; total: number; inserted: number; callsign: string };

/** eQSL.cc. */
export interface EqslConfig {
  /** The eQSL.cc username: usually the callsign. */
  username: string;
  password: string;
  /** Which of the account's QTHs contacts are from: needed when it has more than one. */
  qth_nickname: string;
  /** Send each contact to eQSL as it's logged. */
  realtime: boolean;
}

export interface LotwConfig {
  /** The LoTW login; empty uses the station callsign. */
  callsign: string;
  /** The LoTW website password. */
  password: string;
  /** TQSL's Station Location to sign uploads with. */
  station_location: string;
  /** TQSL itself; empty looks in the usual places. */
  tqsl_path: string;
  /** Sign and upload each contact with TQSL as it's logged. */
  realtime: boolean;
}

export interface BackupConfig {
  /** Back up by itself: when the database opens, hourly while it's open, and on closing, if it has changed. */
  enabled: boolean;
  /** Where backups go; empty is a Backups folder beside the database. */
  folder: string;
  /** How many to keep; the oldest beyond that are removed. */
  keep: number;
  /** With cloud backups connected: once a backup is in the cloud, keep only the newest on this computer. */
  cloud_only: boolean;
  /** Folders each log is also kept in as ADIF, rewritten as it changes. */
  adif_folders: string[];
}

/** The cloud backups: the account connected, and how the uploads are doing. */
export interface CloudStatus {
  /** The provider connected ("onedrive"), or empty. */
  provider: string;
  provider_name: string;
  account: string;
  /** The providers that can be connected: id, name, and whether this version has them. */
  available: [string, string, boolean][];
  last_upload: string | null;
  last_time: string | null;
  /** This database's backups in the cloud, after the last upload. */
  count: number;
  error: string | null;
  busy: boolean;
}

/** How one ADIF backup folder is doing. */
export interface AdifFolderStatus {
  folder: string;
  last_ok: string | null;
  error: string | null;
}

export const ADIF_BACKUP_ERROR_EVENT = "adif-backup-error";

export interface BackupStatus {
  folder: string;
  count: number;
  latest: string | null;
  latest_time: string | null;
}

export interface ClusterConfig {
  enabled: boolean;
  host: string;
  port: number;
  /** Login callsign; empty uses the station callsign. */
  callsign: string;
  /** Mark, in the cluster list, when your own callsign is spotted. */
  alert_spotted: boolean;
  /** What to alert to when a station is spotted or decoded: "country", "band", "mode", "confirm", "lotw", "award". */
  alert_needed: string[];
  /** Bands whose spots aren't shown, e.g. "2m". */
  hide_bands: string[];
  /** Mode classes whose spots aren't shown: "CW", "PH" (phone) or "DG" (digital). */
  hide_modes: string[];
  /** Listen to the Reverse Beacon Network (CW, RTTY) for stations hearing your callsign. */
  rbn: boolean;
  /** Ask PSK Reporter (digital modes) which stations hear your callsign. */
  psk: boolean;
  /** Clusters the operator has added to the list to choose from, as "host:port". */
  nodes: string[];
  /** A park activation's Spot me goes to the DX cluster too, with the park at the start of the comment. */
  self_spot_parks?: boolean;
}

/** Who's hearing a station now, from the Reverse Beacon Network's skimmers. */
export interface RbnHeard {
  skimmers: number;
  best_snr: number | null;
  best_by: string;
  best_cont: string;
  /** Skimmers on your continent that heard it. */
  near: number;
  conts: string[];
  last: string;
  wpm: number | null;
}

/** A station that heard you: from the Reverse Beacon Network or PSK Reporter. */
export interface HeardReport {
  time: string;
  /** Who heard you. */
  call: string;
  lat: number;
  lon: number;
  freq_khz: number;
  band: string | null;
  mode: string;
  snr: number | null;
  source: "rbn" | "psk";
}
export interface HeardSource {
  on: boolean;
  ok: boolean;
  detail: string;
}
export interface HeardStatus {
  rbn: HeardSource;
  psk: HeardSource;
}

export interface ClusterStatus {
  connected: boolean;
  /** "host:port", while enabled. */
  node: string;
  error: string | null;
  /** After another program logged in with the same name: the name to use here instead (KQ4WLR-1). */
  clash: string | null;
}

/** A DX cluster spot, with the spotted station's country when it's known. */
/** An announced DX operation, from NG3K's list. */
export interface Dxpedition {
  /** First and last days, YYYY-MM-DD. */
  start: string;
  end: string;
  entity: string;
  /** As listed: may be just a prefix, e.g. "3B9". */
  call: string;
  /** Full calls named in the listing, e.g. "3B9/M0CFW". */
  calls: string[];
  qsl: string;
  info: string;
}

/** A forecast for a group of bands, e.g. "30m-20m" by day. */
export interface BandCondition {
  bands: string;
  time: "day" | "night";
  rating: "Good" | "Fair" | "Poor";
}

/** HF propagation, from HamQSL's solar data feed. */
export interface Conditions {
  /** When the feed says it was updated, e.g. "29 Nov 2026 0017 GMT". */
  updated: string;
  solar_flux: string;
  sunspots: string;
  a_index: string;
  k_index: string;
  xray: string;
  solar_wind: string;
  bz: string;
  geomagnetic: string;
  noise: string;
  bands: BandCondition[];
}

export interface ConditionsStatus {
  conditions: Conditions | null;
  fetched: string | null;
}

export type DxpedRow = Dxpedition & { dxcc: number | null };

export interface DxpedStatus {
  /** On the air now or starting in the next 30 days, soonest first. */
  list: DxpedRow[];
  updated: string | null;
}

export type Spot = {
  time: string;
  freq_khz: number;
  call: string;
  spotter: string;
  comment: string;
  band: string | null;
  /** The DX operation this station is on, if it's in NG3K's list. */
  dxpedition?: Dxpedition;
  /** The DXCC number of the spotter's country. */
  spotter_dxcc?: number;
} & Partial<Country>;

export interface ContestList {
  contests: ContestDef[];
  errors: string[];
  user_dir: string;
}

export const api = {
  listContests: () => invoke<ContestList>("list_contests"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) =>
    invoke<void>("save_settings", { settings }),
  databaseStatus: () => invoke<DatabaseState>("database_status"),
  /** Documents/QSOXchange (made if need be), where the database windows start, and a free name for a new one there. */
  databaseFolder: () => invoke<{ folder: string; new_name: string }>("database_folder"),
  /** Open the database at `path` (the default place if null), making it first if `create` and none is there. */
  databaseOpen: (path: string | null, create: boolean) => invoke<DatabaseState>("database_open", { path, create }),
  /** A new log in the open database, opened. */
  logCreate: (name: string, setup: LogSetup) =>
    invoke<LogView>("log_create", { name, setup }).then(fillView),
  logOpen: (id: number) => invoke<LogView>("log_open", { id }).then(fillView),
  logRename: (id: number, name: string) => invoke<LogInfo[]>("log_rename", { id, name }),
  logPin: (id: number, pinned: boolean) => invoke<LogInfo[]>("log_pin", { id, pinned }),
  /** Take a log out of the list; its contacts stay in the database file. */
  logDelete: (id: number) => invoke<LogInfo[]>("log_delete", { id }),
  /** Add a single-log .qsox (or OpenVKCL .ovkcl) file as a new log; the file is left as it was. */
  logImport: (path: string) => invoke<Imported>("log_import", { path }),
  logImportAdif: (path: string) => invoke<ImportedAdif>("log_import_adif", { path }),
  deviceStatus: () => invoke<DeviceStatus>("device_status"),
  /** On a remote: make its key and write the pairing file the desktop opens. */
  devicePairingFile: (path: string, deviceName: string) => invoke<DeviceStatus>("device_pairing_file", { path, deviceName }),
  /** On the desktop: pair the device whose pairing file this is. */
  devicePairFromFile: (path: string) => invoke<DeviceStatus>("device_pair_from_file", { path }),
  deviceUnpair: (id: string) => invoke<DeviceStatus>("device_unpair", { id }),
  /** On a remote: the open log as a signed hand-off file; returns how many contacts. */
  handoffWrite: (path: string) => invoke<number>("handoff_write", { path }),
  /** On a field logger: the open log's contacts as a signed file for another field logger in the field. How many. */
  fieldShareWrite: (path: string) => invoke<number>("field_share_write", { path }),
  /** Another field logger's contacts, checked: from whom, and the logs here for the same activation. */
  fieldShareInspect: (path: string) =>
    invoke<{ device_name: string; log_name: string; matches: [number, string][]; contacts: number }>("field_share_inspect", { path }),
  /** Take them into `into`, or the log for the same activation, or a new one. */
  fieldShareReceive: (path: string, into: number | null) =>
    invoke<{ log_id: number; added: number; repeats: number; view: LogView | null }>("field_share_receive", { path, into }).then((r) => ({ ...r, view: r.view ? fillView(r.view) : null })),
  handoffInspect: (path: string) => invoke<HandoffPreview>("handoff_inspect", { path }),
  handoffReceive: (path: string, into: HandoffInto | null) =>
    invoke<HandoffResult>("handoff_receive", { path, into }).then((r) => ({ ...r, view: r.view ? fillView(r.view) : null })),
  handoffSend: () => invoke<{ added: number; repeats: number; log_name: string }>("handoff_send"),
  handoffListenStatus: () => invoke<ListenStatus>("handoff_listen_status"),
  handoffSetListening: (on: boolean, name: string | null, port: number | null = null) =>
    invoke<ListenStatus>("handoff_set_listening", { on, name, port }),
  handoffPairAnswer: (id: number, accept: boolean) => invoke<void>("handoff_pair_answer", { id, accept }),
  handoffFind: () => invoke<FoundLogger[]>("handoff_find"),
  handoffPairStart: (address: string, deviceName: string) =>
    invoke<{ code: string; desktop_name: string }>("handoff_pair_start", { address, deviceName }),
  handoffPairFinish: (accept: boolean) => invoke<DeviceStatus>("handoff_pair_finish", { accept }),
  handoffHistory: () => invoke<HandoffHistoryEntry[]>("handoff_history"),
  handoffCheck: (address: string | null) => invoke<ConnectionStep[]>("handoff_check", { address }),
  /** Say a QTC line (or header) over the radio with the computer's own speech, through the voice keyer. */
  qtcSpeak: (text: string) => invoke<void>("qtc_speak", { text }),
  /** Sharing the open log with other computers (the host's side). */
  shareStatus: () => invoke<ShareStatus>("share_status"),
  shareStart: (port: number, passphrase: string) => invoke<ShareStatus>("share_start", { port, passphrase }),
  shareStop: () => invoke<ShareStatus>("share_stop"),
  qtcOffer: (to: string) => routed<QtcOffer>("qtc_offer", { to }),
  qtcSend: (to: string, ids: number[], band: string, mode: string, freqKhz: number | null) =>
    routed<Changed>("qtc_send", { to, ids, band, mode, freqKhz }).then(fillChanged),
  logImportN1mm: (path: string) => invoke<ImportedN1mm>("log_import_n1mm", { path }),
  /** A file the system asked to open (a double-clicked .qsodb or .qsox), once. */
  takePendingOpen: () => invoke<string | null>("take_pending_open"),
  /** The call typed on the entry line and not logged yet, or null: closing asks about it first. */
  setUnlogged: (call: string | null) => invoke<void>("set_unlogged", { call }),
  /** Close QSOXchange after all, without logging what's on the entry line. */
  quitNow: () => invoke<void>("quit_now"),
  closeLog: () => invoke<void>("close_log"),
  getLog: () => routed<LogView | null>("get_log").then((v) => v && fillView(v)),
  updateSetup: (setup: LogSetup) => invoke<LogView>("update_setup", { setup }).then(fillView),
  /** Each spotted station judged as the entry line judges a call: a dupe, a new multiplier, or a contact that counts. */
  spotStatus: (spots: { call: string; band: string; mode: string; freq_khz: number | null }[]) =>
    routed<SpotStatus[]>("spot_status", { spots }),
  checkQso: (input: QsoInput) =>
    routed<CheckResult>("check_qso", { input }).then((c) => ({
      ...c,
      result: { ...RESULT_DEFAULTS, ...c.result },
      previous: c.previous.map(fillRow),
    })),
  logQso: (input: QsoInput) =>
    routed<Logged>("log_qso", { input }).then(
      (l): Logged =>
        l.kind === "row"
          ? { kind: "row", row: fillRow(l.row) }
          : l.kind === "delta"
            ? { ...l, rows: l.rows.map(fillRow) }
            : { kind: "view", view: fillView(l.view) },
    ),
  /** `country`: a country chosen by hand (its DXCC number; 0 for the call's own), only when it was changed. */
  updateQso: (qso: Qso, was?: Qso, places?: PlaceEdit, country?: number) =>
    routed<Changed>("update_qso", { qso, was, places, country }).then(fillChanged),
  deleteQso: (id: number) => routed<Changed>("delete_qso", { id }).then(fillChanged),
  /** Several contacts at once: the whole log comes back, scored again. */
  deleteQsos: (ids: number[]) => routed<Changed>("delete_qsos", { ids }).then(fillChanged),
  cabrilloText: () => invoke<string>("cabrillo_text"),
  cabrilloCheck: () => invoke<CabrilloFinding[]>("cabrillo_check"),
  connectionLog: () => invoke<ConnectionEntry[]>("connection_log"),
  /** A report for the developers (passwords, keys and tokens left out). */
  diagnostics: () => invoke<string>("diagnostics"),
  /** A few lines about this QSOXchange (version, system, radio, open log), for a new GitHub issue. */
  issueContext: () => invoke<[string, string][]>("issue_context"),
  /** The same, saved as a .txt file at `path`. */
  diagnosticsSave: (path: string) => invoke<void>("diagnostics_save", { path }),
  /** The diagnostics report to another app (email, Drive, a browser): on a phone or tablet. */
  diagnosticsShare: () => invoke<void>("diagnostics_share"),
  /** On a phone: a place in the share folder for a file named `name`, and handing files there to another app. */
  sharePath: (name: string) => invoke<string>("share_path", { name }),
  shareFiles: (paths: string[], title: string) => invoke<void>("share_files", { paths, title }),
  /** On a phone: a file written to share, saved into Downloads/QSOXchange; where it went. */
  saveToDownloads: (path: string, name: string, mime: string) => invoke<string>("save_to_downloads", { path, name, mime }),
  /** A file written to share, saved where the user chooses in the phone's Save as window: where, or null if closed. */
  /** QSOXchange behind the other apps, as Home does (a phone's Back with nothing open). */
  appToBack: () => invoke<void>("app_to_back"),
  /** The newest release's version (a phone's update check: it has no updater). */
  latestVersion: () => invoke<string>("latest_version"),
  saveAs: (path: string, name: string, mime: string) => invoke<string | null>("save_as", { path, name, mime }),
  /** On a phone: a file chosen in the open window (content://), copied where it can be read; its path. */
  copyIn: (uri: string) => invoke<string>("copy_in", { uri }),
  /** Note what happened to the chat's connection, for Settings › Connections. */
  noteChat: (ok: boolean, text: string) => invoke<void>("connection_log_note", { service: "chat", ok, text }).catch(() => {}),
  exportCabrillo: (path: string) => invoke<void>("export_cabrillo", { path }),
  /** Write the files POTA takes (one for each park and UTC day) into `folder`. */
  exportPota: (folder: string) => invoke<PotaFile[]>("export_pota", { folder }),
  /** Hand the open log's files (a park's upload files, and the whole log as ADIF) to another app: Android's share
   * sheet. Returns their names. */
  shareLog: () => invoke<string[]>("share_log"),
  /** Icom radios nearby over Bluetooth, and those paired before (the Android app): for choosing the IC-705. */
  bleScan: () => invoke<BleRadio[]>("ble_scan"),
  /** The USB serial devices plugged into the phone (the Android app). */
  usbList: () => invoke<UsbDevice[]>("usb_list"),
  /** The IC-705's CI-V traffic kept (tuning, PTT, CW and pairing, in hex, newest last). */
  rigTraffic: () => invoke<string[]>("rig_traffic"),
  /** Forget the IC-705: its link dropped, and this device pairs afresh next time (a new ID for the radio). */
  bleForget: () => invoke<void>("ble_forget"),
  /** Keep the screen on while QSOXchange is in front (a phone or tablet), or let it sleep again. */
  keepAwake: (on: boolean) => invoke<void>("keep_awake", { on }),
  /** The phone's own font size, as a scale (1 standard; 1 on a computer). */
  fontScale: () => invoke<number>("font_scale"),
  /** What's known about each park reference, offline: looked up before, or in POTA's downloaded list. */
  parkLookup: (references: string[]) => invoke<(ParkInfo | null)[]>("park_lookup", { references }),
  /** A position from a USB or Bluetooth GPS, if one is plugged in and has a fix. */
  gpsFix: () => invoke<{ latitude: number; longitude: number; locator: string; port: string } | null>("gps_fix"),
  /** This computer's own position, from its location service (a Mac's Location Services, or Windows' own); elsewhere "none". */
  deviceLocation: () =>
    invoke<
      | { kind: "fix"; latitude: number; longitude: number; accuracy_m: number }
      | { kind: "denied" }
      | { kind: "none" }
    >("device_location"),
  /** The parks nearest a position, closest first, from the park lists kept on this computer. */
  parksNear: (latitude: number, longitude: number) =>
    invoke<(ParkInfo & { km: number })[]>("parks_near", { latitude, longitude }),
  /** For each reference, whether the park list that would hold it is kept on this computer. */
  parksCheckable: (references: string[]) => invoke<boolean[]>("parks_checkable", { references }),
  /** The 6-character grid locator of a position. */
  locatorOf: (latitude: number, longitude: number) => invoke<string | null>("locator_of", { latitude, longitude }),
  /** Look the references up online and keep them, with their maps, for the field. */
  parkPrepare: (references: string[]) =>
    invoke<{ reference: string; info: ParkInfo | null; error: string | null }[]>("park_prepare", { references }),
  parkMap: (reference: string) => invoke<ParkMap | null>("park_map", { reference }),
  /** The map around any position (a silo, a summit, you): its tiles fetched first with internet, then kept. */
  mapAt: (latitude: number, longitude: number) => invoke<ParkMap | null>("map_at", { latitude, longitude }),
  /** The wider map around where you are (about 50 km across), for the parks near you in a new park log. */
  areaMap: (latitude: number, longitude: number) => invoke<ParkMap | null>("area_map", { latitude, longitude }),
  /** The same park in the other program (a POTA park's VKFF reference, or the other way), for a two-fer. */
  parkTwins: (reference: string) => invoke<ParkInfo[]>("park_twins", { reference }),
  /** The activators on the air now (POTA's and ParksnPeaks' spots), newest first. */
  parkSpots: () => invoke<ParkSpot[]>("park_spots"),
  /** The spots of your own activation, newest first: who's heard you (people, and the RBN's skimmers). */
  mySpots: (call: string, references: string[]) => invoke<ParkSpot[]>("my_spots", { call, references }),
  /** The weather at a position, in a line. */
  /** The storm watch at a position: the first thunderstorm, and the first gust of `gustKmh` or more, in the next
   * `hours` (times in Unix seconds; a storm's value its WMO code, a gust's its km/h). */
  /** Lightning detected near a position in the last 15 minutes (off until Blitzortung agrees: an error then). */
  lightningNear: (latitude: number, longitude: number, radiusKm: number) =>
    invoke<import("$lib/lightning").Near | null>("lightning_near", { latitude, longitude, radiusKm }),
  weatherWatch: (latitude: number, longitude: number, hours: number, gustKmh: number) =>
    invoke<{ storm: { at: number; value: number } | null; gust: { at: number; value: number } | null }>("weather_watch", { latitude, longitude, hours, gustKmh }),
  weatherAt: (latitude: number, longitude: number) => invoke<string>("weather_at", { latitude, longitude }),
  /** The AUSParks park list: how many parks, and when a newer one was loaded (null: the one built in). */
  ausparksStatus: () => invoke<{ count: number; updated: string | null }>("ausparks_status"),
  /** Load a newer AUSParks list from its directory's Download CSV. */
  ausparksLoad: (path: string) => invoke<{ count: number; updated: string | null }>("ausparks_load", { path }),
  /** The open contest log's multipliers still to work. */
  contestMissing: () => invoke<MissingMults[]>("contest_missing"),
  /** Debug mults: each contact's multipliers (by contact ID), as the score counts them. */
  contestMultTrace: () => invoke<[number, MultStep[]][]>("contest_mult_trace"),
  /** The countries, CQ zones and band countries worked in the open log's valid contacts, from the calls where need be. */
  contestWorked: () => invoke<{ countries: number; zones: number; band_countries: number }>("contest_worked"),
  /** The open contest log's run so far, then the other logs of the same contest (other years), newest first. */
  contestHistory: () => invoke<ContestRun[]>("contest_history"),
  /** The contacts made from a park across every log (each station once per band, mode and UTC day). */
  parkContactsTotal: (reference: string) => invoke<number>("park_contacts_total", { reference }),
  /** Spot an activator for each reference (POTA's to POTA, WWFF's to ParksnPeaks): a sentence for each, ✗ for a
   * failure. `spotter` is who's spotting, when it isn't the activator themselves. */
  parkSpot: (spots: { activator: string; spotter?: string; reference: string; freq_khz: number; mode: string; comment: string }[]) =>
    invoke<string[]>("park_spot", { spots }),
  /** Upload the open log's POTA files to pota.app: a sentence for each, ✗ for a failure. */
  potaUpload: () => invoke<string[]>("pota_upload"),
  /** Sign in to pota.app with these settings, to check them. */
  /** The station's smart plugs as they are now: where, their names, and whether they're on. */
  protectPlugRead: (plug: PlugConfig) => invoke<{ address: string; name: string; on: boolean }[]>("protect_plug_read", { plug }),
  /** The station's power switched on or off at its smart plugs; what was done, said. */
  protectPlugSwitch: (plug: PlugConfig, on: boolean) => invoke<string>("protect_plug_switch", { plug, on }),
  /** The Antenna Genius's antennas and radio ports. */
  protectGeniusRead: (genius: GeniusConfig) => invoke<GeniusReading>("protect_genius_read", { genius }),
  /** The UltimaRF's status: its port, automatic selection, band, and whether it's transmitting or faulted. */
  protectUltimaRead: (genius: GeniusConfig) =>
    invoke<{ port: number; auto: boolean; radio: string; band: string; ptt: boolean; rf: boolean; fault: boolean; cause: number; result: number; phase: number; swr: number | null }>(
      "protect_ultima_read",
      { genius },
    ),
  /** The radios disconnected from their antennas (never while transmitting), or put back as they were. */
  protectGeniusSwitch: (genius: GeniusConfig, disconnect: boolean) => invoke<string>("protect_genius_switch", { genius, disconnect }),
  potaTest: (pota: PotaConfig) => invoke<string>("pota_test", { pota }),
  /** The uploads to pota.app and what became of them, newest first. */
  potaJobs: () => invoke<PotaJob[]>("pota_jobs"),
  /** The references that can be spotted from here now: their service can be reached. Posts nothing. */
  parkSpottable: (references: string[]) => invoke<string[]>("park_spottable", { references }),
  /** Bring the main window back in front (from a window popped out): out of the Dock, shown, on a screen. */
  showMainWindow: () => invoke<void>("show_main_window"),
  /** SOTA's summit list kept here (about 25 MB, fetched once): how many summits, and when. */
  summitsStatus: () => invoke<{ count: number; updated: string | null }>("summits_status"),
  summitsDownload: () => invoke<{ count: number; updated: string | null }>("summits_download"),
  /** The summits nearest a position (within 30 km), closest first. */
  summitsNear: (latitude: number, longitude: number) => invoke<(SummitInfo & { km: number })[]>("summits_near", { latitude, longitude }),
  summitLookup: (reference: string) => invoke<SummitInfo | null>("summit_lookup", { reference }),
  /** The park lists kept: how many parks and silos (and silos alone: none until fetched), and when. */
  potaListStatus: () => invoke<{ count: number; updated: string | null; silos: number }>("pota_list_status"),
  potaListDownload: () => invoke<{ count: number; updated: string | null; silos: number }>("pota_list_download"),
  /** Returns how many contacts were exported. */
  exportAdif: (path: string, from: string | null, to: string | null) =>
    invoke<number>("export_adif", { path, from, to }),
  importAdif: (path: string, from: string | null, to: string | null) =>
    invoke<ImportResult>("import_adif", { path, from, to }).then((r) => ({ ...r, view: fillView(r.view) })),
  ctyStatus: () => invoke<CtyStatus>("cty_status"),
  ctyDownload: () => invoke<CtyStatus>("cty_download"),
  ctyImport: (path: string) => invoke<CtyStatus>("cty_import", { path }),
  codeLists: () => invoke<CodeListStatus[]>("code_lists"),
  codeListDownload: (file: string) => invoke<CodeListStatus[]>("code_list_download", { file }),
  codeListImport: (file: string, path: string) => invoke<CodeListStatus[]>("code_list_import", { file, path }),
  exportScoreSheet: (path: string) =>
    invoke<void>("export_score_sheet", { path }),
  rigConnect: (config: RigConfig) => invoke<void>("rig_connect", { config }),
  rigDisconnect: () => invoke<void>("rig_disconnect"),
  rigStatus: () => invoke<RigStatus>("rig_status"),
  keyerInfo: () => invoke<KeyerInfo>("keyer_info"),
  /** Key the radio and play a message file. */
  keyerPlay: (file: string) => invoke<void>("keyer_play", { file }),
  /** Send a CW message (macros filled in) through the radio's keyer or a WinKeyer; `id` names the key. */
  keyerSendCw: (id: string, text: string) => invoke<void>("keyer_send_cw", { id, text }),
  /** Stop playing (unkeying the radio) or recording. */
  keyerStop: () => invoke<void>("keyer_stop"),
  wsjtxStatus: () => invoke<WsjtxStatus>("wsjtx_status"),
  /** The key a chat server gave this callsign when it registered it, if any. */
  chatKey: (server: string, call: string) => invoke<string | null>("chat_key", { server, call }),
  /** Keep (or, with null, forget) the key a chat server gave this callsign. */
  chatKeySet: (server: string, call: string, key: string | null) => invoke<void>("chat_key_set", { server, call, key }),
  /** Where TQSL is (from `path`, or the usual places), or null if it isn't. */
  lotwTqsl: (path: string) => invoke<string | null>("lotw_tqsl", { path }),
  /** Mark the contacts LoTW has confirmed as confirmed. */
  /** LoTW's confirmations since the last fetch for this log, or with `all` every one. */
  lotwSync: (config: LotwConfig, all = false) =>
    invoke<SyncResult>("lotw_sync", { config, all }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Sign the contacts not yet sent to LoTW with TQSL, upload them and mark them sent. */
  /** Sign and send the contacts not yet sent to LoTW, or with `ids` those contacts. */
  lotwUpload: (config: LotwConfig, ids?: number[]) =>
    invoke<{ sent: number; message: string; view: LogView }>("lotw_upload", { config, ids: ids ?? null }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Check an eQSL username and password: what eQSL says. */
  eqslTest: (config: EqslConfig) => invoke<string>("eqsl_test", { config }),
  /** eQSL's confirmations (your eQSL inbox) since the last fetch for this log, or with `all` every one. */
  eqslSync: (config: EqslConfig, all = false) =>
    invoke<SyncResult>("eqsl_sync", { config, all }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Send the contacts not yet on eQSL, or with `ids` those contacts, and mark them sent. */
  eqslUpload: (config: EqslConfig, ids?: number[]) =>
    invoke<{ message: string; view: LogView }>("eqsl_upload", { config, ids: ids ?? null }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Back up the open database now; returns the backup's path. */
  /** The newest backup to another app (Drive, email): a phone's share sheet. Its name. */
  backupShare: () => invoke<string>("backup_share"),
  backupNow: () => invoke<string>("backup_now"),
  /** Save all of QSOXchange's settings to a file, with the window's own preferences (JSON). */
  settingsExport: (path: string, browser: string) => invoke<number>("settings_export", { path, browser }),
  /** Put back settings saved to a file; returns the window's preferences (JSON) to restore. */
  settingsImport: (path: string) => invoke<string>("settings_import", { path }),
  /** The cloud backups' account and how the uploads are doing. */
  cloudStatus: () => invoke<CloudStatus>("cloud_status"),
  /** Connect a cloud account for backups, signing in in the browser. */
  cloudConnect: (provider: string) => invoke<CloudStatus>("cloud_connect", { provider }),
  cloudDisconnect: () => invoke<void>("cloud_disconnect"),
  /** Upload the newest backup now, if the cloud hasn't got it. */
  cloudSyncNow: () => invoke<CloudStatus>("cloud_sync_now"),
  gridsWorked: () => invoke<[string, string, boolean][]>("grids_worked"),
  chaseGet: () => invoke<unknown[]>("chase_get"),
  chaseSet: (list: unknown[]) => invoke<void>("chase_set", { list }),
  bandsWorked: (calls: string[]) => invoke<string[][]>("bands_worked", { calls }),
  /** For each spot (a call and its band), who the RBN's skimmers have heard in the last ten minutes. */
  rbnHeard: (spots: [string, string | null][]) => invoke<{ on: boolean; heard: (RbnHeard | null)[] }>("rbn_heard", { spots }),
  workedAll: () => invoke<[number, string, string, boolean, boolean][]>("worked_all"),
  adifBackupStatus: () => invoke<AdifFolderStatus[]>("adif_backup_status"),
  /** The open database's backups, with `config` (being edited) where given; null with no database open. */
  backupStatus: (config?: BackupConfig) => invoke<BackupStatus | null>("backup_status", { config: config ?? null }),
  /** Record from the microphone into a file in the voice folder until stopped. */
  keyerRecord: (file: string) => invoke<void>("keyer_record", { file }),
  rigModels: () => invoke<RigModel[]>("rig_models"),
  flexDiscover: () => invoke<FlexRadio[]>("flex_discover"),
  serialPorts: () => invoke<SerialPort[]>("serial_ports"),
  rotatorModels: () => invoke<RigModel[]>("rotator_models"),
  rotatorConnect: (config: RotatorConfig) => invoke<void>("rotator_connect", { config }),
  rotatorStatus: () => invoke<RotatorStatus>("rotator_status"),
  /** Turn the antenna to `azimuth`, degrees from north. */
  rotatorTurn: (azimuth: number) => invoke<void>("rotator_turn", { azimuth }),
  /** To exactly this number as the controller counts it (below 0 or past 360 too): no wrapping, no second try. */
  rotatorTurnExact: (azimuth: number) => invoke<void>("rotator_turn_exact", { azimuth }),
  rotatorStop: () => invoke<void>("rotator_stop"),
  antennaConnect: (config: AntennaConfig) => invoke<void>("antenna_connect", { config }),
  antennaStatus: () => invoke<AntennaStatus>("antenna_status"),
  /** Tune the antenna to `khz`, in `direction` or the one it's in. */
  antennaTune: (khz: number, direction?: AntennaDirection) => invoke<void>("antenna_tune", { khz, direction: direction ?? null }),
  antennaDirection: (direction: AntennaDirection) => invoke<void>("antenna_direction", { direction }),
  antennaRetract: () => invoke<void>("antenna_retract"),
  /** Home the elements and send them back out, to put the controller back in step (SteppIR). */
  antennaCalibrate: () => invoke<void>("antenna_calibrate"),
  appVersion: () => invoke<string>("app_version"),
  /** Note in the diagnostics how far start-up has got. */
  startupMark: (what: string) => invoke<void>("startup_mark", { what }).catch(() => {}),
  scpStatus: () => invoke<ScpStatus>("scp_status"),
  scpDownload: () => invoke<ScpStatus>("scp_download"),
  scpImport: (path: string) => invoke<ScpStatus>("scp_import", { path }),
  scpLookup: (partial: string) => routed<ScpMatches>("scp_lookup", { partial }),
  qrzTest: (config: QrzConfig) => invoke<string>("qrz_test", { config }),
  hamqthTest: (config: QrzConfig) => invoke<string>("hamqth_test", { config }),
  /** Your note about a station (VK2ABC/P's is VK2ABC's), and keeping one (empty takes it out). */
  callNote: (call: string) => invoke<string | null>("call_note", { call }),
  setCallNote: (call: string, note: string) => invoke<void>("set_call_note", { call, note }),
  /** Where a call's country is, from the country file. */
  /** Where every country is: [DXCC number, latitude, longitude]. */
  dxccCoords: () => invoke<[number, number, number][]>("dxcc_coords"),
  /** Every current DXCC entity, from the country file, by prefix. */
  dxccEntities: () => invoke<DxccEntity[]>("dxcc_entities"),
  /** Save a PNG picture (its bytes) to a file. */
  savePng: (path: string, data: number[]) => invoke<void>("save_png", { path, data }),
  /** Write a web page (the contest report) to a file the user chose, ending in .html. */
  saveHtml: (path: string, text: string) => invoke<void>("save_html", { path, text }),
  /** NOAA's aurora forecast: [lon, lat, chance %] flat, and the time it's for. */
  aurora: () => invoke<{ points: number[]; forecast: string }>("aurora"),
  /** Save a recorded WebM video: its bytes go raw, the path in a header. */
  saveVideo: (path: string, data: Uint8Array) => invoke<void>("save_video", data, { headers: { path: encodeURIComponent(path) } }),
  /** Where each call's country is, as [latitude, longitude]; null where it isn't known. */
  callPlaces: (calls: string[]) => invoke<([number, number] | null)[]>("call_places", { calls }),
  callPlace: (call: string) => invoke<Place | null>("call_place", { call }),
  qrzLookup: (call: string) => invoke<QrzInfo | null>("qrz_lookup", { call }),
  /** Send the contacts not yet in the QRZ Logbook (500 at a time). */
  qrzUpload: (key: string, ids?: number[]) =>
    invoke<{ message: string; view: LogView }>("qrz_upload", { key, ids: ids ?? null }).then((r) => ({ ...r, view: fillView(r.view) })),
  qrzSync: (key: string) =>
    invoke<SyncResult>("qrz_sync", { key }).then((r) => ({ ...r, view: fillView(r.view) })),
  importConfirmations: (path: string) =>
    invoke<SyncResult>("import_confirmations", { path }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Check the token, and that the callsign is on its account. */
  clublogTest: (config: ClubLogConfig) => invoke<string>("clublog_test", { config }),
  /** Send the contacts not yet on Club Log, or with `all` every one. */
  clublogUpload: (config: ClubLogConfig, all = false, ids?: number[]) =>
    invoke<{ message: string; view: LogView }>("clublog_upload", { config, all, ids: ids ?? null }).then((r) => ({ ...r, view: fillView(r.view) })),
  clublogSync: (config: ClubLogConfig) =>
    invoke<SyncResult>("clublog_sync", { config }).then((r) => ({ ...r, view: fillView(r.view) })),
  /** Save the cluster settings and reconnect. */
  clusterConnect: (config: ClusterConfig) => invoke<ClusterStatus>("cluster_connect", { config }),
  clusterStatus: () => invoke<ClusterStatus>("cluster_status"),
  clusterRefresh: () => invoke<void>("cluster_refresh"),
  clusterSpots: () => invoke<Spot[]>("cluster_spots"),
  heardReports: () => invoke<HeardReport[]>("heard_reports"),
  heardStatus: () => invoke<HeardStatus>("heard_status"),
  /** Spot a station to the DX cluster; returns the line sent. */
  clusterSpot: (call: string, freqKhz: number, comment: string) =>
    invoke<string>("cluster_spot", { call, freqKhz, comment }),
  /** Tune the radio, and set its mode if given, where its connection allows (TCI); false if it couldn't. */
  rigTune: (hz: number, mode: string | null = null) => invoke<boolean>("rig_tune", { hz: Math.round(hz), mode }),
  conditionsStatus: () => invoke<ConditionsStatus>("conditions_status"),
  conditionsDownload: () => invoke<ConditionsStatus>("conditions_download"),
  dxpedStatus: () => invoke<DxpedStatus>("dxped_status"),
  dxpedDownload: () => invoke<DxpedStatus>("dxped_download"),
};

export const RIG_STATUS_EVENT = "rig-status";
export const ROTATOR_STATUS_EVENT = "rotator-status";
export const ANTENNA_STATUS_EVENT = "antenna-status";
/** Closing was held: a contact is typed but not logged. The payload is its call. */
export const CONFIRM_CLOSE_EVENT = "confirm-close";

/** A log is waiting to be opened: fetch it with `takePendingOpen`. */
export const OPEN_FILE_EVENT = "open-file";
export const CLUSTER_SPOT_EVENT = "cluster-spot";
/** The place of the call being typed, for the map in its own window. */
export const TYPED_PLACE_EVENT = "typed-place";
export const CLUSTER_STATUS_EVENT = "cluster-status";
export const HEARD_REPORTS_EVENT = "heard-reports";
export const HEARD_STATUS_EVENT = "heard-status";
/** The main window's log changed: popped-out panels fetch it again. */
/** A band clicked in a popped-out panel, for the main window to go to. */
export const GO_TO_BAND_EVENT = "go-to-band";
/** A station to look up, chosen in a popped-out panel, for the main window to show. */
export const LOOKUP_SPOT_EVENT = "lookup-spot";
/** Settings asked for from a popped-out panel: the section to open, for the main window. */
export const OPEN_SETTINGS_EVENT = "open-settings";
/** A change another operator made to the log this computer is sharing, and who has joined it. */
export const SHARED_CHANGE_EVENT = "shared-change";
export const SHARED_ONLINE_EVENT = "shared-online";
export const LOG_CHANGED_EVENT = "log-changed";
/** A spot clicked in a popped-out panel, for the main window's entry line to work. */
export const USE_SPOT_EVENT = "use-spot";

export function emptyStation(): Station {
  return {
    callsign: "",
    operators: "",
    name: "",
    email: "",
    address: "",
    city: "",
    state: "",
    postcode: "",
    country: "",
    club: "",
    locator: "",
  };
}

/** "UTC" or "local", for labelling times shown with the helpers below. */
export function zoneLabel(): string {
  return timeZone.local ? "local" : "UTC";
}

function parts(d: Date) {
  return timeZone.local
    ? [
        d.getFullYear(),
        d.getMonth() + 1,
        d.getDate(),
        d.getHours(),
        d.getMinutes(),
        d.getSeconds(),
      ]
    : [
        d.getUTCFullYear(),
        d.getUTCMonth() + 1,
        d.getUTCDate(),
        d.getUTCHours(),
        d.getUTCMinutes(),
        d.getUTCSeconds(),
      ];
}

/** "2026-08-15T03:05:00Z" -> "0305", in the display time zone. */
export function hhmm(iso: string): string {
  const [, , , h, m] = parts(new Date(iso));
  return `${pad(h)}${pad(m)}`;
}

/** How long until `iso`, e.g. "in 60 mins", "in 1 h 15 mins", or "now". */
export function untilText(iso: string, now: Date = new Date()): string {
  const mins = Math.ceil((new Date(iso).getTime() - now.getTime()) / 60_000);
  if (mins <= 0) return "now";
  if (mins < 60) return mins === 1 ? "in 1 min" : `in ${mins} mins`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (m === 0) return h === 1 ? "in 1 hour" : `in ${h} hours`;
  return `in ${h} h ${m} min${m === 1 ? "" : "s"}`;
}

/** Time left until `iso` as "2:59:41" or "4:05", or null once it has passed. */
export function countdownText(iso: string, now: Date = new Date()): string | null {
  const secs = Math.ceil((new Date(iso).getTime() - now.getTime()) / 1000);
  if (secs <= 0) return null;
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

/** "13:05:09" in the display time zone. */
export function clockText(d: Date): string {
  const [, , , h, m, s] = parts(d);
  return `${pad(h)}:${pad(m)}:${pad(s)}`;
}

/** "2026-08-15T03:05:00Z" -> "2026-08-15 03:05", in the display time zone. */
export function dateTimeText(iso: string): string {
  const [y, mo, d, h, m] = parts(new Date(iso));
  return `${y}-${pad(mo)}-${pad(d)} ${pad(h)}:${pad(m)}`;
}

/** Parse "YYYY-MM-DD HH:MM" in the display time zone to an ISO string, or null if malformed. */
export function parseDateTimeText(text: string): string | null {
  const m = text
    .trim()
    .match(/^(\d{4})-(\d{2})-(\d{2})[ T](\d{1,2}):?(\d{2})$/);
  if (!m) return null;
  const f = [+m[1], +m[2] - 1, +m[3], +m[4], +m[5]] as const;
  const d = timeZone.local ? new Date(...f) : new Date(Date.UTC(...f));
  return isNaN(d.getTime()) ? null : d.toISOString();
}

/** "2026-08-15T03:05:00Z" -> "2026-08-15", in the display time zone. */
export function dateText(iso: string): string {
  const [y, mo, d] = parts(new Date(iso));
  return `${y}-${pad(mo)}-${pad(d)}`;
}

/**
 * The start (or with `end`, the last millisecond) of a "YYYY-MM-DD" day in the
 * display time zone, as an ISO string; null for an empty or malformed date.
 */
export function dayBound(date: string, end = false): string | null {
  const m = date.trim().match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!m) return null;
  const f = [+m[1], +m[2] - 1, +m[3] + (end ? 1 : 0)] as const;
  const t = timeZone.local ? new Date(...f).getTime() : Date.UTC(...f);
  return isNaN(t) ? null : new Date(end ? t - 1 : t).toISOString();
}

/** A From/To date range of whole days; empty strings leave that end open. */
export interface DateRange {
  from: string;
  to: string;
}

/** A test for whether an ISO time falls inside `range`. */
export function rangeTest(range: DateRange): (iso: string) => boolean {
  const from = dayBound(range.from);
  const to = dayBound(range.to, true);
  const f = from ? new Date(from).getTime() : -Infinity;
  const t = to ? new Date(to).getTime() : Infinity;
  return (iso) => {
    const x = new Date(iso).getTime();
    return x >= f && x <= t;
  };
}

/** Phone, CW or data: the mode classes DXCC awards count by. */
export function modeClass(mode: string): "PH" | "CW" | "DG" {
  if (["PH", "SSB", "USB", "LSB", "AM", "FM", "DIGITALVOICE"].includes(mode)) return "PH";
  return mode === "CW" ? "CW" : "DG";
}

/** Signal report assumed when none is typed; "" for modes that exchange dB reports. */
/**
 * Why `rst` isn't a valid report in `mode`, or null if it is (blank uses the
 * default). Phone, CW and RTTY take 59 or 599. WSJT-X modes report dB like
 * -10, and a contest's DG takes either of those or a dB report.
 */
export function reportProblem(mode: string, rst: string): string | null {
  const r = rst.trim().replace(/\+$/, "");
  if (!rst.trim()) return null;
  const rs = /^[1-5][1-9]$/.test(r);
  const rstOk = /^[1-5][1-9][1-9]$/.test(r);
  const signal = rs || rstOk;
  const db = /^[+-]\d{1,2}$/.test(rst.trim());
  if (mode === "DG") return signal || db ? null : "must be like 59 or 599, or a report in dB like -10";
  if (["RY", "RTTY", "PSK31", "OLIVIA", "SSTV"].includes(mode) || modeClass(mode) === "CW" || modeClass(mode) === "PH") {
    return signal ? null : "must be like 59 or 599";
  }
  return db ? null : "must be a signal report in dB like -10 or +05";
}

export function defaultRst(mode: string): string {
  const c = modeClass(mode);
  if (c === "PH") return "59";
  if (c === "CW" || ["RY", "RTTY", "PSK31", "OLIVIA", "SSTV", "DG"].includes(mode)) return "599";
  return "";
}

/**
 * The general-log mode for what the radio reports (Hamlib/FLRig/TCI names), or
 * null to keep `current`, e.g. on a data mode when a digital mode is already chosen.
 */
export function generalMode(rigMode: string, current: string): string | null {
  const m = rigMode.trim().toUpperCase();
  const data = m.startsWith("PKT") || m.startsWith("DATA") || m.startsWith("DIG") || m.includes("-D");
  if (data) return modeClass(current) === "DG" && current !== "RTTY" ? null : "FT8";
  if (m.startsWith("CW")) return "CW";
  if (m.startsWith("RTTY") || m.startsWith("FSK")) return "RTTY";
  if (["AM", "SAM"].includes(m)) return "AM";
  if (["FM", "WFM", "FMN", "NFM"].includes(m)) return "FM";
  if (["USB", "LSB", "SSB", "DSB"].includes(m)) return "SSB";
  if (["D-STAR", "DSTAR", "DV", "FDV", "FREEDV"].includes(m)) return "DIGITALVOICE";
  return null;
}

/** Confirmed by LoTW, a QSL card or QRZ Logbook. */
export function isConfirmed(r: QsoRow): boolean {
  return r.confirmed;
}

/** Minute-precision entry can sit slightly ahead of wall clock; only warn past this slack. */
const FUTURE_QSO_SLACK_MS = 60_000;

/** True when a parsed QSO time is meaningfully after wall-clock now. */
export function isFutureQsoTime(iso: string | null, now: Date = new Date()): boolean {
  if (!iso) return false;
  return new Date(iso).getTime() - now.getTime() > FUTURE_QSO_SLACK_MS;
}

/** A 4, 6, 8 or 10 character Maidenhead locator, e.g. "QF22", "RF73hc", "RF73hc34". */
export function isLocator(text: string): boolean {
  return /^[A-R]{2}\d{2}([A-X]{2}(\d{2}([A-X]{2})?)?)?$/i.test(text.trim());
}

export function pad(n: number): string {
  return n.toString().padStart(2, "0");
}

export function formatFreq(hz: number | null): string {
  if (hz == null) return "";
  const khz = hz / 1000;
  return khz.toLocaleString("en-AU", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

export function errorText(e: unknown): string {
  return typeof e === "string"
    ? e
    : e instanceof Error
      ? e.message
      : JSON.stringify(e);
}
