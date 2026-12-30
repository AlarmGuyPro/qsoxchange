<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import ActivationPanel from "./ActivationPanel.svelte";
  import SummitPanel from "./SummitPanel.svelte";
  import ParkSpots from "./ParkSpots.svelte";
  import MySpots from "./MySpots.svelte";
  import { MySpots as MySpotsWatch } from "$lib/myspots.svelte";
  import ClusterPanel from "./ClusterPanel.svelte";
  import ChatPanel from "./ChatPanel.svelte";
  import { spotMode } from "$lib/bandplan";
  import PlaceMap from "./PlaceMap.svelte";
  import { SOTA_DATA_ALLOWED } from "$lib/sota";
  import { POTA_UPLOAD_ALLOWED } from "$lib/pota";
  import { locate } from "$lib/location";
  import {
    api,
    defaultRst,
    errorText,
    qsoOf,
    type CheckResult,
    type ChatConfig,
    type ClusterStatus,
    type LogView,
    type ParkSpot,
    type Qso,
    type QsoInput,
    type QsoRow,
    type QrzInfo,
    type Spot,
  } from "$lib/api";
  import { bandOfKhz, parseFreqKhz } from "$lib/bands";
  import { startKhz } from "$lib/bandplan";
  import { countdown } from "$lib/countdown";
  import { setHue, setTheme, theme } from "$lib/theme.svelte";
  import { scale, setTextSize, TEXT_SIZES, textSize } from "$lib/textsize.svelte";

  /** A size bigger or smaller than the one in use, from the choices (BIGGER, SMALLER). */
  function stepSize(step: 1 | -1) {
    const sizes = TEXT_SIZES.map(([s]) => s).filter((s): s is number => typeof s === "number");
    const now = scale();
    const next = step > 0 ? sizes.find((s) => s > now + 0.01) : [...sizes].reverse().find((s) => s < now - 0.01);
    setTextSize(next ?? (step > 0 ? sizes.at(-1)! : sizes[0]));
  }

  /** Accent colours to choose with a tap (hue; null is the standard amber), and the slider for any other. */
  const ACCENTS: [string, number | null][] = [["Amber", null], ["Green", 140], ["Teal", 180], ["Blue", 215], ["Violet", 275], ["Red", 0]];
  import { parkRefs } from "$lib/exchange";
  import { isMobile } from "$lib/platform";
  import { onBack } from "$lib/backstack";
  import { callThenSpace, describeFieldCommands, FIELD_HELP, looksLikeCall, multipleCalls, parseFieldCommand, type FieldCommand } from "$lib/fieldcmd";
  import { isAusParks, isSiota, parkProgram } from "$lib/exchange";

  /** The log on a phone or tablet, out in the field: a big entry card (call, their park or summit, reports, band and
   * mode), the contacts newest first, and the activation's progress and the park spots beside them on a tablet, or a
   * tab away on a phone. The same logging, checks and panels as the desktop's, laid out for a thumb. */
  let {
    view,
    radioKhz = null,
    radioMode = null,
    notice = "",
    noticeIsError = false,
    onlog,
    onedit,
    ondelete,
    onpark,
    onmenu,
    onsettings,
    qrzEnabled = false,
    onnew,
    onsave,
    clusterSpots = [],
    clusterStatus = null,
    chat = null,
    stationCall = "",
  }: {
    view: LogView;
    radioKhz?: number | null;
    /** The connected radio's mode, as Hamlib names it (USB, CW, PKTUSB…): the log's follows it. */
    radioMode?: string | null;
    /** The last thing said (logged, an error): shown under the top bar for a moment. */
    notice?: string;
    noticeIsError?: boolean;
    onlog: (input: QsoInput) => Promise<void>;
    onedit: (row: QsoRow) => void;
    ondelete: (id: number) => Promise<void>;
    /** Move to other parks (or another summit): the references sent from the next contact on. */
    onpark?: (code: string) => void;
    /** The Log menu (new, open, export, share), opened under the button. */
    onmenu: (e: MouseEvent) => void;
    onsettings: () => void;
    /** QRZ.com (or HamQTH) is set up: a call is looked up as it's typed, for the name and where. */
    qrzEnabled?: boolean;
    /** Start another activation (the quick start). */
    onnew?: () => void;
    /** A contact changed (a NOTE added to it): as the edit window saves it. */
    onsave?: (qso: Qso, was: Qso) => Promise<void>;
    /** The DX cluster's spots (as filtered in its settings) and its connection, for an everyday log's Spots tab. */
    clusterSpots?: Spot[];
    clusterStatus?: ClusterStatus | null;
    /** The chat (Settings › Chat), for the Chat tab, and the callsign it chats as. */
    chat?: ChatConfig | null;
    stationCall?: string;
  } = $props();

  const pota = $derived(view.contest.number_rules === "pota");
  const sota = $derived(view.contest.number_rules === "sota");
  const activation = $derived(pota || sota);
  const mine = $derived(pota ? parkRefs(view.setup.sent_number) : sota ? [view.setup.sent_number] : []);

  /** Band, mode and frequency kept between logs: a new activation starts where the last one was. */
  const LAST_KEY = "qsoxchange.field.last";
  function lastUsed(): { band?: string; mode?: string; freq?: string; power?: string } {
    try {
      return JSON.parse(localStorage.getItem(LAST_KEY) ?? "{}");
    } catch {
      return {};
    }
  }
  const kept = lastUsed();
  const pick = (want: string | undefined, from: string[], fallback: string) =>
    want && from.includes(want) ? want : from.includes(fallback) ? fallback : (from[0] ?? fallback);

  // What's typed. Band and mode start where the last contact was (in this log, or the last one).
  let call = $state("");
  let theirRef = $state("");
  let sentRst = $state("");
  let rcvdRst = $state("");
  let name = $state("");
  let comment = $state("");
  let more = $state(false);
  let band = $state(untrack(() => pick(view.qsos.at(-1)?.band ?? kept.band, view.contest.bands, "20m")));
  let mode = $state(untrack(() => pick(view.qsos.at(-1)?.mode ?? kept.mode, view.contest.modes, "SSB")));
  let freqText = $state(untrack(() => view.qsos.at(-1)?.freq_khz?.toString() ?? kept.freq ?? ""));
  /** The power (5W, a command), kept with each contact from then on; kept between logs, as a rig's is. */
  let power = $state(typeof kept.power === "string" ? kept.power : "");
  /** Who's at the radio (OP/VK2ABC), when it isn't you: for this log, until OP puts it back. */
  let operator = $state("");
  $effect(() => {
    const last = { band, mode, freq: freqText, power };
    try {
      localStorage.setItem(LAST_KEY, JSON.stringify(last));
    } catch {
      // Not kept: the next log starts on 20m.
    }
  });
  let busy = $state(false);
  let error = $state("");
  let callInput: HTMLInputElement | undefined = $state();
  /** The box after the call's: the report sent, where Space (and Enter, if chosen) goes on to. */
  let sentInput: HTMLInputElement | undefined = $state();

  const rst = $derived(defaultRst(mode));
  const freqKhz = $derived(parseFreqKhz(freqText));

  /** The kHz box being typed in: the radio's readings don't overwrite it meanwhile. */
  let freqEditing = $state(false);
  /** A frequency typed in the kHz box (Enter, or leaving it): the radio goes there, in the mode it's in. */
  function freqChosen() {
    freqEditing = false;
    const khz = parseFreqKhz(freqText);
    if (khz != null && khz !== radioKhz) tuneRadio(khz);
  }

  /** A radio connected (the IC-705 over Bluetooth, say): the band, mode and frequency follow it. */
  $effect(() => {
    const khz = radioKhz;
    if (khz == null || untrack(() => freqEditing)) return;
    untrack(() => {
      freqText = String(khz);
      const b = bandOfKhz(khz);
      if (b && view.contest.bands.includes(b)) band = b;
    });
  });
  $effect(() => {
    const m = radioMode?.toUpperCase();
    if (!m) return;
    untrack(() => {
      const modes = view.contest.modes;
      const data = m.startsWith("PKT");
      // A data mode on the radio: the log's data mode, as chosen (FT8, FT4…), or FT8.
      const want = data
        ? (["FT8", "FT4", "RTTY", "PSK31", "JS8"].includes(mode) ? mode : "FT8")
        : m === "USB" || m === "LSB"
          ? "SSB"
          : m === "CWR"
            ? "CW"
            : m === "RTTYR"
              ? "RTTY"
              : m === "DV"
                ? "DIGITALVOICE"
                : m;
      if (modes.includes(want) && want !== mode) mode = want;
    });
  });
  /** Tune the radio (when there's one) to what was typed or tapped: a band, a mode, a frequency, a park spot. Said
   * as it's done, and said if the radio wouldn't. */
  function tuneRadio(khz: number, m?: string) {
    if (radioKhz == null) return;
    const what = `${(khz / 1000).toFixed(3)} MHz${m ? `, ${m}` : ""}`;
    sayHere(`Radio to ${what}…`);
    api
      .rigTune(khz * 1000, m ?? null)
      .then((tuned) => sayHere(tuned ? `Radio on ${what}.` : "The radio isn't connected now."))
      .catch((e) => sayHere(`The radio didn't tune to ${what}: ${errorText(e)}`));
  }

  /** A band chosen: with a radio, it goes there too, back where this log last worked the band, or where the mode
   * usually starts on it (14.074 for FT8, 14.030 for CW, 14.250 for SSB). */
  function chooseBand(b: string) {
    band = b;
    if (radioKhz == null) return;
    const last = view.qsos.findLast((q) => q.band === b && q.freq_khz != null);
    const khz = last?.freq_khz ?? startKhz(b, mode);
    if (khz != null) tuneRadio(khz, mode);
    else sayHere(`Tune the radio to ${b} by hand: there's no usual place for ${mode} there.`);
  }

  /** A mode chosen: with a radio, it changes mode where it is, but for FT8 and FT4, which go to their frequency. */
  function chooseMode(m: string) {
    mode = m;
    if (radioKhz == null) return;
    const dial = m === "FT8" || m === "FT4" ? startKhz(band, m) : null;
    tuneRadio(dial ?? radioKhz, m);
  }

  // A frequency typed puts the band where it is.
  $effect(() => {
    const b = freqKhz != null ? bandOfKhz(freqKhz) : null;
    if (b && untrack(() => view.contest.bands.includes(b))) band = b;
  });

  /** Calls are typed fast with one thumb: capitals, and a full stop for the slash (VK2ABC.P). Not in a frequency
   * (14.074, .247), which has no letters, or a spot's comment. Spaces stay, between commands (14.074 FT8). */
  function tidyCall(e: Event & { currentTarget: HTMLInputElement }) {
    const el = e.currentTarget;
    const at = el.selectionStart;
    const text = el.value.toUpperCase();
    // A note or a spot's comment as typed, after its command word; a call in capitals. Word by word: in "7.144 CW"
    // the frequency keeps its point; in "VK2ABC.P" the call gets its slash.
    const words = /^(NOTES?|SPOT|SPOTME|SPME|TODO|QRV|QSY|QRX)\s/.exec(text);
    // A power or a band above 1 GHz (0.5W, 1.2G) keeps its point too: it's a number.
    const number = (w: string) => /^\d+[.,]\d+(W|G|GHZ)$/.test(w);
    call = words
      ? words[1] + el.value.slice(words[1].length)
      : text.replace(/\S+/g, (w) => (/[A-Z]/.test(w) && !number(w) ? w.replace(/\./g, "/") : w));
    error = "";
    // A space after a call: on to the reports.
    const done = callThenSpace(call, cmdContext);
    if (done) {
      el.value = call = done;
      sentInput?.focus();
      return;
    }
    el.value = call;
    if (at != null) el.setSelectionRange(at, at);
  }
  function tidyRef(e: Event & { currentTarget: HTMLInputElement }) {
    theirRef = e.currentTarget.value.toUpperCase();
  }

  function input(): QsoInput {
    return {
      time: nextTime,
      call: call.trim(),
      band,
      mode,
      freq_khz: freqKhz,
      sent_rst: sentRst.trim() || rst,
      rcvd_rst: rcvdRst.trim() || rst,
      rcvd_nr: "",
      rcvd_exch: theirRef.trim(),
      sent_exch: "",
      rcvd_locator: check?.known_locator || ownQrz?.grid || "",
      name: name.trim() || check?.known_name || ownQrz?.name || "",
      qth: "",
      // For WAS: QRZ.com's state for this call, as the desktop keeps it.
      state: ownQrz?.state ?? "",
      comment: comment.trim(),
      power,
      operator,
    };
  }

  // A UTC clock: a field log is kept in UTC, and the phone shows local time.
  let now = $state(Date.now());
  onMount(() => {
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });

  /** The next contact's time, set by a command (1432Z, -5m): it's logged at that time, then it's back to now. */
  let nextTime = $state<string | null>(null);
  let help = $state(false);
  /** What a command did (or a spot said), for a while. */
  let said = $state("");
  let saidTimer: ReturnType<typeof setTimeout> | undefined;
  function sayHere(text: string) {
    said = text;
    clearTimeout(saidTimer);
    saidTimer = setTimeout(() => (said = ""), 10_000);
  }

  const lastFreq = $derived(view.qsos.findLast((q) => q.freq_khz != null)?.freq_khz ?? null);
  /** What's typed, read as commands (20m, CW, 14.074, 1432Z, SPOT…), or null for a call. */
  const cmdContext = $derived({ bands: view.contest.bands, modes: view.contest.modes, freqKhz: freqKhz ?? radioKhz ?? lastFreq, now: new Date(now) });
  const cmds = $derived(parseFieldCommand(call, cmdContext));

  /** Several calls typed at once, with commas: each logged as its own contact. */
  const severalCalls = $derived(cmds ? null : multipleCalls(call));

  async function apply(list: FieldCommand[]) {
    for (const c of list) {
      // A band or mode alone tunes the radio there; with a frequency in the same line, the frequency does.
      const withFreq = list.some((x) => x.kind === "freq");
      if (c.kind === "band") withFreq ? (band = c.band) : chooseBand(c.band);
      else if (c.kind === "mode") withFreq ? (mode = c.mode) : chooseMode(c.mode);
      else if (c.kind === "freq") {
        freqText = String(c.khz);
        band = c.band;
        const m = list.find((x) => x.kind === "mode");
        tuneRadio(c.khz, m?.kind === "mode" ? m.mode : mode);
      } else if (c.kind === "time") nextTime = c.time;
      else if (c.kind === "now") nextTime = null;
      else if (c.kind === "help") help = !help;
      else if (c.kind === "undo") {
        const last = view.qsos.reduce<QsoRow | null>((a, q) => (!a || q.id > a.id ? q : a), null);
        if (!last) return sayHere("There's no contact to take out.");
        await ondelete(last.id);
        sayHere(`Took out ${last.call} (${hhmm(last.time)}).`);
      } else if (c.kind === "note") {
        const last = view.qsos.reduce<QsoRow | null>((a, q) => (!a || q.id > a.id ? q : a), null);
        if (!last || !onsave) return sayHere("There's no contact to put the note on yet.");
        const was = qsoOf(last);
        await onsave({ ...was, comment: was.comment ? `${was.comment}; ${c.text}` : c.text }, was);
        sayHere(`Noted on ${last.call}: “${c.text}”.`);
      } else if (c.kind === "spot") await spot(c.comment);
      else if (c.kind === "share") await share();
      else if (c.kind === "theme") setTheme(c.mode);
      else if (c.kind === "power") {
        power = String(c.watts);
        sayHere(`${c.watts} W from the next contact on.`);
      } else if (c.kind === "operator") {
        operator = c.call === view.setup.station.callsign.toUpperCase() ? "" : c.call;
        sayHere(operator ? `${operator} at the radio from the next contact on.` : `Back to ${view.setup.station.callsign || "you"} at the radio.`);
      } else if (c.kind === "todo") {
        todos = [...todos, { text: c.text, done: false }];
        sayHere(`Reminder kept: “${c.text}” (in the Activation tab).`);
      } else if (c.kind === "weather") await weather();
      else if (c.kind === "size") stepSize(c.step);
    }
    if (!list.some((c) => ["spot", "undo", "help", "share", "note", "theme", "size", "power", "operator", "todo", "weather"].includes(c.kind)))
      sayHere(`Now: ${describeFieldCommands(list)}.`);
  }

  /** The screen kept on through an activation (as long as QSOXchange is in front): a choice kept on this device. */
  /** QSOXchange's own number row, under the entry line (between it and the keyboard) while a call or park is typed: one tap for a digit or the
   * slash with any keyboard (Gboard shows none in a text box unless its own taller number row is switched on). */
  const NUMROW_KEY = "qsoxchange.field.numrow";
  let numRow = $state(
    (() => {
      try {
        return localStorage.getItem(NUMROW_KEY) !== "0";
      } catch {
        return true;
      }
    })(),
  );
  $effect(() => {
    const on = numRow;
    try {
      localStorage.setItem(NUMROW_KEY, on ? "1" : "0");
    } catch {
      // Not kept: it's on again next time.
    }
  });
  /** The box the number row types into: the call's or the park's, while it has the keyboard. */
  let numFor = $state<HTMLInputElement | null>(null);
  function numFocus(e: FocusEvent) {
    numFor = e.currentTarget as HTMLInputElement;
  }
  function numBlur(e: FocusEvent) {
    const el = e.currentTarget;
    // A moment later: a tap on the row itself keeps the box focused (see numKey), and another box may have it now.
    setTimeout(() => {
      if (numFor === el && document.activeElement !== el) numFor = null;
    }, 150);
  }
  /** Type `key` into the box where its cursor is, as the keyboard would (its input handler tidies it). */
  function numKey(e: PointerEvent, key: string) {
    e.preventDefault();
    const el = numFor;
    if (!el) return;
    const from = el.selectionStart ?? el.value.length;
    const to = el.selectionEnd ?? from;
    el.setRangeText(key, from, to, "end");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  }
  /** Enter after a call goes on to the reports, rather than logging it: a choice kept on this device. The last box's
   * Enter logs, as the phone's keyboard has Next in the ones before. A command's Enter does it either way. */
  const ENTER_NEXT_KEY = "qsoxchange.field.enternext";
  let enterNext = $state(
    (() => {
      try {
        return localStorage.getItem(ENTER_NEXT_KEY) === "1";
      } catch {
        return false;
      }
    })(),
  );
  $effect(() => {
    const on = enterNext;
    try {
      localStorage.setItem(ENTER_NEXT_KEY, on ? "1" : "0");
    } catch {
      // Not kept: Enter logs again next time.
    }
  });
  function callKey(e: KeyboardEvent) {
    if (e.key !== "Enter" || !enterNext || !callThenSpace(`${call} `, cmdContext)) return;
    e.preventDefault();
    sentInput?.focus();
  }
  const NUM_KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "/"];
  /** The keyboard's up: the page is made shorter by its height (MainActivity), so the window is well under the
   * screen's. A box can keep the focus with the keyboard put away (Back does that). */
  let keyboardUp = $state(false);
  onMount(() => {
    const look = () => (keyboardUp = innerHeight < screen.height * 0.75);
    look();
    addEventListener("resize", look);
    return () => removeEventListener("resize", look);
  });
  let typing = $derived(!!numFor && keyboardUp);

  const AWAKE_KEY = "qsoxchange.field.awake";
  let awake = $state(
    (() => {
      try {
        return localStorage.getItem(AWAKE_KEY) !== "0";
      } catch {
        return true;
      }
    })(),
  );
  $effect(() => {
    const on = awake;
    try {
      localStorage.setItem(AWAKE_KEY, on ? "1" : "0");
    } catch {
      // Not kept: it's on again next time.
    }
    api.keepAwake(on).catch(() => {});
  });
  // Out of the field view (a computer trying it, say): the screen sleeps as it would.
  onMount(() => () => void api.keepAwake(false).catch(() => {}));

  /** The log's files to another app (email, Drive, a browser for the POTA upload page). */
  let sharing = $state(false);
  let shared = $state("");
  async function share() {
    sharing = true;
    try {
      const names = await api.shareLog();
      shared = `Shared ${names.length === 1 ? names[0] : `${names.length} files: ${names.join(", ")}`}.`;
    } catch (e) {
      shared = errorText(e);
    } finally {
      sharing = false;
      sayHere(shared);
    }
  }
  /** A backup of the whole database to another app (Drive, email): a phone lost in the field takes its logs with it. */
  async function sendBackup() {
    sharing = true;
    try {
      shared = `Sent ${await api.backupShare()}: choose Drive (or email) to keep it off the phone.`;
    } catch (e) {
      shared = errorText(e);
    } finally {
      sharing = false;
      sayHere(shared);
    }
  }

  /** Upload the POTA parks' files to pota.app (once POTA has approved it). */
  let uploading = $state(false);
  const potaParks = $derived(pota ? mine.filter((r) => parkProgram(r) === "POTA") : []);
  async function uploadPota() {
    uploading = true;
    try {
      shared = (await api.potaUpload()).join(" ");
    } catch (e) {
      shared = errorText(e);
    } finally {
      uploading = false;
      sayHere(shared);
    }
  }
  const shareWhat = $derived(
    pota
      ? `The upload files for ${mine.filter((r) => !isAusParks(r)).join(" and ") || "your park"} (one for each, and each UTC day for POTA), and the whole log as ADIF.`
      : sota
        ? "The whole log as ADIF: what the SOTA database, or your own logbook, takes."
        : "The whole log as ADIF, for your own logbook.",
  );

  /** Spot yourself on each reference (POTA's to POTA, WWFF's to ParksnPeaks), on the frequency and mode on the card. */
  async function spot(text: string) {
    if (sota) return sayHere("Summit spotting isn't in QSOXchange yet: spot yourself on SOTAwatch.");
    const refs = mine.filter((r) => !isAusParks(r));
    if (!pota || !refs.length) return sayHere("Only a park activation can be spotted from here.");
    const khz = freqKhz ?? radioKhz ?? lastFreq;
    if (!khz) return sayHere("Type the frequency first (like 14.285), then SPOT.");
    sayHere(`Spotting ${refs.join(", ")} on ${khz} kHz ${mode}…`);
    try {
      const out = await api.parkSpot(
        refs.map((reference) => ({ activator: view.setup.station.callsign, reference, freq_khz: khz, mode, comment: text })),
      );
      sayHere(out.join(" "));
    } catch (e) {
      sayHere(`Not spotted: ${errorText(e)}`);
    }
  }

  /** This activation's reminders (TODO photo the sign), kept on this device with the log until they're cleared. */
  const todoKey = $derived(`qsoxchange.field.todo.${view.path}`);
  let todos = $state<{ text: string; done: boolean }[]>([]);
  $effect(() => {
    const key = todoKey;
    untrack(() => {
      try {
        todos = JSON.parse(localStorage.getItem(key) ?? "[]");
      } catch {
        todos = [];
      }
    });
  });
  $effect(() => {
    const text = JSON.stringify(todos);
    try {
      localStorage.setItem(untrack(() => todoKey), text);
    } catch {
      // Not kept: they last until QSOXchange closes.
    }
  });

  /** Each park's map, kept for the field as soon as the log's open (while there's internet), not only once the Map
   * tab's been looked at: a park with no signal showed a blank map. Tiles already kept aren't fetched again. */
  const mapsFor = $derived(pota ? mine.join(",") : "");
  $effect(() => {
    const refs = mapsFor ? mapsFor.split(",") : [];
    if (!refs.length) return;
    const t = setTimeout(async () => {
      const infos = await api.parkLookup(refs).catch(() => []);
      for (const p of infos) if (p?.latitude != null && p.longitude != null) await api.mapAt(p.latitude, p.longitude).catch(() => null);
    }, 3000);
    return () => clearTimeout(t);
  });

  /** The weather where you are (or at the park, when the phone won't say where it is): now, and storms coming. */
  async function weather() {
    sayHere("Looking at the weather…");
    let at: { latitude: number; longitude: number } | null = await locate().catch(() => null);
    if (!at && !sota) {
      const infos = await api.parkLookup([...mine]).catch(() => []);
      const p = infos.find((i) => i?.latitude != null && i.longitude != null);
      if (p) at = { latitude: p.latitude!, longitude: p.longitude! };
    }
    if (!at) return sayHere("Where are you? Allow the location (or pick a park with a known position) for the weather.");
    try {
      sayHere(`Weather: ${await api.weatherAt(at.latitude, at.longitude)}`);
    } catch (e) {
      sayHere(`No weather: ${errorText(e)}`);
    }
  }

  /** Who's heard you: your activation's spots (POTA's and ParksnPeaks'), looked at every two minutes. */
  const heard = new MySpotsWatch();
  // By the call and parks as text: the log's view is new with every contact, and so is the list of parks made from
  // it, so watching the list itself asked POTA and ParksnPeaks again after each contact, not every two minutes.
  const spotsFor = $derived(pota && view.setup.station.callsign && mine.length ? `${view.setup.station.callsign}|${mine.join(",")}` : "");
  $effect(() => {
    const [call, list] = spotsFor.split("|");
    return heard.watch(spotsFor ? call : "", list ? list.split(",") : []);
  });
  const mySpots = $derived(heard.spots);
  /** The latest spot of you by a person, in the last half hour, for the log's line: you're being heard. */
  const myBase = $derived(view.setup.station.callsign.toUpperCase().split("/").sort((a, b) => Number(/\d/.test(b)) - Number(/\d/.test(a)) || b.length - a.length)[0] ?? "");
  const heardBy = $derived(
    mySpots.find(
      (s) =>
        s.source.toUpperCase() !== "RBN" &&
        !/^RBN\b/i.test(s.comments) &&
        // Your own SPOT isn't someone hearing you.
        !s.spotter.toUpperCase().split("/").includes(myBase) &&
        now - new Date(s.time).getTime() < 30 * 60_000,
    ) ?? null,
  );
  const skimmers = $derived(
    new Set(mySpots.filter((s) => (s.source.toUpperCase() === "RBN" || /^RBN\b/i.test(s.comments)) && now - new Date(s.time).getTime() < 15 * 60_000).map((s) => s.spotter))
      .size,
  );
  const minsAgo = (t: string) => Math.max(0, Math.round((now - new Date(t).getTime()) / 60_000));

  /** A contact held down: its own little menu (edit or delete), rather than the edit window straight away. */
  let held = $state<QsoRow | null>(null);
  let deleting = $state(false);
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let holdFrom: { x: number; y: number } | null = null;
  /** The tap that ends a hold isn't also a tap on the contact. */
  let heldNow = false;
  function holdStart(e: PointerEvent, q: QsoRow) {
    heldNow = false;
    holdFrom = { x: e.clientX, y: e.clientY };
    clearTimeout(holdTimer);
    holdTimer = setTimeout(() => openHeld(q), 500);
  }
  function holdMove(e: PointerEvent) {
    // Scrolling the list isn't a hold.
    if (holdFrom && Math.hypot(e.clientX - holdFrom.x, e.clientY - holdFrom.y) > 10) holdEnd();
  }
  function holdEnd() {
    clearTimeout(holdTimer);
    holdFrom = null;
  }
  function openHeld(q: QsoRow) {
    holdEnd();
    if (q.from_device) {
      heldNow = true;
      return sayHere(`${q.call} was logged on ${q.from_device}: change it there (here it's only counted)`);
    }
    heldNow = true;
    deleting = false;
    held = q;
    navigator.vibrate?.(15);
  }
  function tapped(q: QsoRow) {
    if (heldNow) {
      heldNow = false;
      return;
    }
    // Another field logger's contact (shared in the field): counted here, changed on that device.
    if (q.from_device) return sayHere(`${q.call} was logged on ${q.from_device}: change it there (here it's only counted)`);
    onedit(q);
  }
  async function deleteHeld() {
    if (!held) return;
    if (!deleting) {
      deleting = true;
      return;
    }
    const q = held;
    held = null;
    deleting = false;
    try {
      await ondelete(q.id);
      sayHere(`Deleted ${q.call} (${hhmm(q.time)}z).`);
    } catch (e) {
      sayHere(`Not deleted: ${errorText(e)}`);
    }
  }

  // The call checked as it's typed: a dupe, worked before, where it is.
  let check = $state<CheckResult | null>(null);
  let checkedFor = $state("");
  let seq = 0;
  $effect(() => {
    const c = call.trim();
    void band;
    void mode;
    void theirRef;
    if (c.length < 3 || untrack(() => cmds) || c.includes(",")) {
      check = null;
      checkedFor = "";
      return;
    }
    const n = ++seq;
    const timer = setTimeout(() => {
      api
        .checkQso(untrack(input))
        .then((r) => {
          if (n === seq) {
            check = r;
            checkedFor = c;
          }
        })
        .catch(() => {});
    }, 200);
    return () => clearTimeout(timer);
  });
  const shown = $derived(checkedFor === call.trim() ? check : null);

  // QRZ.com (or HamQTH), as the desktop's entry line does: looked up soon after typing stops, for the name and where.
  let qrz = $state<QrzInfo | null>(null);
  let qrzFor = $state("");
  let qrzError = $state("");
  $effect(() => {
    const c = call.trim().toUpperCase();
    qrz = null;
    qrzError = "";
    if (!qrzEnabled || !looksLikeCall(c) || untrack(() => cmds)) return;
    const timer = setTimeout(async () => {
      try {
        const info = await api.qrzLookup(c);
        if (c !== untrack(() => call.trim().toUpperCase())) return;
        qrz = info;
        qrzFor = c;
        if (!info) qrzError = "not on QRZ.com";
      } catch (e) {
        if (c === untrack(() => call.trim().toUpperCase())) qrzError = errorText(e);
      }
    }, 250);
    return () => clearTimeout(timer);
  });
  /** QRZ's answer for the call in the box now (not one typed before it). */
  const ownQrz = $derived(qrz && qrzFor === call.trim().toUpperCase() ? qrz : null);
  const qrzPlace = $derived(ownQrz ? [ownQrz.city, ownQrz.state].filter(Boolean).join(", ") : "");

  // The name the log or QRZ.com knows for the call, put in the Name box (#93), where it's seen and can be changed. One
  // typed isn't replaced; one put in for the call before is, when the call changes.
  let autoName = "";
  $effect(() => {
    const known = shown?.known_name || ownQrz?.name || "";
    untrack(() => {
      if (!name.trim() || name === autoName) {
        name = known;
        autoName = known;
      }
    });
  });

  /** A call that doesn't look like one (VK5IRJIBBERISH): asked about once, then logged as it is if Log's pressed again. */
  let oddAsked = $state("");
  const country = $derived(shown?.dx?.country.country ?? shown?.place?.country ?? "");

  /** The last contacts logged here (one, or several typed at once), for a moment: Undo takes them out again. */
  let undo = $state<{ ids: number[]; call: string } | null>(null);
  let undoTimer: ReturnType<typeof setTimeout> | undefined;

  async function log(e?: Event) {
    e?.preventDefault();
    const c = call.trim();
    if (!c || busy) return;
    if (cmds) {
      busy = true;
      try {
        await apply(cmds);
        call = "";
      } catch (err) {
        // Said, and left in the box to correct: it used to go without a word.
        error = errorText(err);
      } finally {
        busy = false;
        callInput?.focus();
      }
      return;
    }
    const several = multipleCalls(c);
    if (several) {
      busy = true;
      error = "";
      const before = new Set(view.qsos.map((q) => q.id));
      /** Those logged, so one failing part way still leaves Undo for the rest (and trying again doesn't log them twice). */
      const logged: string[] = [];
      const offerUndo = async () => {
        await tick();
        const added = view.qsos.filter((q) => !before.has(q.id)).map((q) => q.id);
        clearTimeout(undoTimer);
        undo = added.length ? { ids: added, call: logged.join(", ") } : null;
        undoTimer = setTimeout(() => (undo = null), 8000);
      };
      try {
        // Each its own contact, at the same time, band, mode and reports.
        const base = { ...input(), name: "", rcvd_locator: "" };
        for (const one of several) {
          await onlog({ ...base, call: one });
          logged.push(one);
        }
        await offerUndo();
        call = theirRef = sentRst = rcvdRst = name = comment = "";
        nextTime = null;
        p2p = more = false;
        check = null;
        callInput?.focus();
      } catch (err) {
        if (logged.length) {
          await offerUndo();
          // Only those not yet logged are left to try again.
          call = several.filter((x) => !logged.includes(x)).join(" ");
          error = `${logged.join(", ")} logged; ${several.find((x) => !logged.includes(x))}: ${errorText(err)}`;
        } else error = errorText(err);
      } finally {
        busy = false;
      }
      return;
    }
    if (/^\d+([.,]\d+)?(G|GHZ)$/i.test(c)) {
      error = `This log doesn't take that band: its bands are ${view.contest.bands.join(", ")}.`;
      return;
    }
    if (/^\d+([.,]\d+)?W$/i.test(c)) {
      error = "Power is 1 W to 2000 W, like 5W or 0.5W.";
      return;
    }
    if (/^[.,]\d/.test(c)) {
      error = "Type the whole frequency first (like 7.144): then .074 changes the kHz.";
      return;
    }
    if (/\s/.test(c)) {
      error = "That isn't a call or a command: type ? for the commands.";
      return;
    }
    if (shown?.result.invalid) {
      error = shown.result.invalid;
      return;
    }
    if (!looksLikeCall(c) && oddAsked !== c.toUpperCase()) {
      oddAsked = c.toUpperCase();
      error = `${c.toUpperCase()} doesn't look like a call. Check it, or press ⬆ again to log it as it is.`;
      return;
    }
    busy = true;
    error = "";
    try {
      const before = new Set(view.qsos.map((q) => q.id));
      await onlog(input());
      await tick();
      const added = view.qsos.find((q) => !before.has(q.id) && q.call === c);
      clearTimeout(undoTimer);
      undo = added ? { ids: [added.id], call: c } : null;
      undoTimer = setTimeout(() => (undo = null), 8000);
      call = theirRef = sentRst = rcvdRst = name = comment = "";
      nextTime = null;
      p2p = more = false;
      check = null;
      callInput?.focus();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function undoLast() {
    if (!undo) return;
    const { ids } = undo;
    undo = null;
    clearTimeout(undoTimer);
    for (const id of ids) await ondelete(id);
  }

  /** A park spot tapped: the activator's call, park, band and frequency on the card (for a park-to-park). */
  /** Which spots the Spots tab shows: the DX cluster's, or the parks' (POTA and ParksnPeaks). An activation starts on
   * the parks (park-to-park), an everyday log on the cluster: it showed only parks, which isn't DX. */
  let spotsFrom = $state<"cluster" | "parks">(untrack(() => (activation ? "parks" : "cluster")));
  // Another log opened: an activation's spots (parks, summits) or an everyday log's (the DX cluster) again. It was
  // chosen only once, so an activation started from an everyday log stayed on the cluster.
  $effect(() => {
    spotsFrom = activation ? "parks" : "cluster";
  });

  /** A DX cluster spot tapped: its call, band, frequency and mode on the entry, and the radio there. */
  function workDx(s: Spot) {
    call = s.call.toUpperCase();
    theirRef = "";
    p2p = false;
    freqText = s.freq_khz.toString();
    const m = s.band ? spotMode(s.band, s.freq_khz, s.comment) : null;
    const wanted = m && view.contest.modes.includes(m) ? m : null;
    if (wanted) mode = wanted;
    const b = bandOfKhz(s.freq_khz);
    if (b && view.contest.bands.includes(b)) band = b;
    tuneRadio(s.freq_khz, wanted ?? mode);
    tab = "log";
    callInput?.focus();
  }

  function workSpot(s: ParkSpot) {
    call = s.activator.toUpperCase();
    theirRef = s.reference;
    p2p = true;
    freqText = s.freq_khz.toString();
    tuneRadio(s.freq_khz, s.mode.toUpperCase());
    const m = s.mode.toUpperCase();
    if (view.contest.modes.includes(m)) mode = m;
    tab = "log";
    callInput?.focus();
  }

  // The newest first; an activation is a few hundred contacts at most, but a big general log is cut short.
  const recent = $derived(view.qsos.slice(-300));
  // The newest kept in sight: at the foot of the list, just above the entry.
  let listEl: HTMLOListElement | undefined = $state();
  $effect(() => {
    void view.qsos.length;
    void tab;
    tick().then(() => listEl && (listEl.scrollTop = listEl.scrollHeight));
  });
  /** The band, mode and frequency buttons, shown from their pill. */
  let picker = $state(false);
  /** Their park (or summit) box, for a park-to-park: shown from the P2P pill, or while it has something in it. */
  let p2p = $state(false);
  const showRef = $derived(p2p || !!theirRef.trim());
  const today = $derived(new Date().toISOString().slice(0, 10));
  const onDay = $derived(view.qsos.filter((q) => !q.dupe && q.time.startsWith(today)).length);

  /** AUSParks' and SiOTA's contacts in every log (their count builds over visits), looked up as contacts are logged. */
  let totals = $state<Record<string, number>>({});
  $effect(() => {
    void view.qsos.length;
    for (const r of untrack(() => mine).filter((r) => isAusParks(r) || isSiota(r))) {
      api
        .parkContactsTotal(r)
        .then((n) => (totals = { ...totals, [r]: n }))
        .catch(() => {});
    }
  });
  /** How far the activation is from counting: the header's countdown (null for a log that isn't one). */
  const toGo = $derived(activation ? countdown(sota ? "sota" : "pota", mine, view.qsos, today, totals) : null);
  const parksWorked = $derived(new Set(view.qsos.flatMap((q) => parkRefs(q.park || (pota ? q.rcvd_exch : "")))));

  const utc = $derived(new Date(now).toISOString().slice(11, 16));

  // The band and mode chosen kept in sight in their rows (20m is off the edge of a phone's).
  let cardEl: HTMLFormElement | undefined = $state();
  $effect(() => {
    void band;
    void mode;
    tick().then(() => cardEl?.querySelectorAll(".chips .on").forEach((c) => c.scrollIntoView({ block: "nearest", inline: "center" })));
  });

  /** On a phone, one pane at a time; on a tablet, the log and the side pane (activation or spots) together. */
  let tab = $state<"log" | "activation" | "spots" | "map" | "chat">("log");
  const side = $derived(tab === "spots" ? "spots" : tab === "map" ? "map" : tab === "chat" ? "chat" : "activation");
  /** Chat messages from others that came in while the Chat tab wasn't showing, for its badge. */
  let chatMissed = $state(0);
  const chatOn = $derived(!!chat?.enabled && !!chat.server.trim() && !!stationCall.trim());
  // Back from another tab (the map zoomed in, the spots) comes back to the log, rather than leaving the app.
  $effect(() => {
    if (tab === "log") return;
    return onBack(() => (tab = "log"));
  });
  // And closes a sheet that's open: the field commands, a contact held, the band and mode picker.
  $effect(() => {
    if (help) return onBack(() => (help = false));
  });
  $effect(() => {
    if (held) return onBack(() => (held = null));
  });
  $effect(() => {
    if (picker) return onBack(() => (picker = false));
  });

  /** The activation's place for the map: its first park or silo with a position, or its summit. */
  let place = $state<{ latitude: number; longitude: number; label: string } | null>(null);
  let placeChecked = $state(false);
  /** Where you are, looked for when the map's shown. */
  let me = $state<{ latitude: number; longitude: number } | null>(null);
  $effect(() => {
    if (side !== "map") return;
    const refs = [...mine];
    let current = true;
    (async () => {
      let found: typeof place = null;
      if (sota && refs[0]) {
        // Not SOTA's data until it has approved QSOXchange (lib/sota.ts): the summit isn't on the map till then.
        const s = SOTA_DATA_ALLOWED ? await api.summitLookup(refs[0]).catch(() => null) : null;
        if (s) found = { latitude: s.latitude, longitude: s.longitude, label: `${s.reference} ${s.name}` };
      } else {
        const infos = await api.parkLookup(refs).catch(() => []);
        const i = infos.findIndex((p) => p?.latitude != null && p.longitude != null);
        const info = i >= 0 ? infos[i] : null;
        if (info) found = { latitude: info.latitude!, longitude: info.longitude!, label: `${info.reference} ${info.name}` };
      }
      if (current) {
        place = found;
        placeChecked = true;
      }
      const here = await locate().catch(() => null);
      if (current && here) me = { latitude: here.latitude, longitude: here.longitude };
    })();
    return () => (current = false);
  });
  const hhmm = (t: string) => t.slice(11, 16);
</script>

<div class="field" class:mobile={isMobile} data-tab={tab}>
  <header>
    <button class="icon" onclick={onmenu} aria-label="Log menu" title="New, open, export and share logs">☰</button>
    <div class="who">
      <span class="mycall mono">{view.setup.station.callsign || "No call"}</span>
      {#if mine.length}
        <span class="refs mono" title={mine.join(" · ")}>{mine[0]}{#if mine.length > 1}<span class="more"> +{mine.length - 1}</span>{/if}</span>
      {:else}
        <span class="refs">{view.name}</span>
      {/if}
    </div>
    {#if onnew}<button class="icon" onclick={onnew} aria-label="Start another activation" title="Start another activation">＋</button>{/if}
    {#if toGo}
      <button
        class="count togo"
        class:done={toGo.done}
        onclick={() => (tab = "activation")}
        title={toGo.each.map((e) => `${e.ref}: ${e.have} of ${e.need}`).join(" · ") + " (the activation's pane has more)"}
      >
        {#if toGo.done}
          <b>✓</b><span class="word">counts</span>
        {:else if toGo.hf}
          <b>1</b><span class="word">on HF</span>
        {:else}
          <b>{toGo.left}</b><span class="word">to go</span>
        {/if}
      </button>
    {:else}
      <span class="count" title="Contacts today (UTC)"><b>{onDay}</b><span class="word">today</span></span>
    {/if}
    <span class="utc mono" title="UTC">{utc}<small>Z</small></span>
    <button class="icon" onclick={onsettings} aria-label="Settings" title="Settings">⚙</button>
  </header>

  {#if notice}<div class="notice" class:error={noticeIsError}>{notice}</div>{/if}

  <div class="body">
    <section class="main" aria-label="Log a contact">
      <!-- The contacts, oldest first, the newest just above the entry (and kept in sight as they're logged). -->
      <ol class="qsos" aria-label="Contacts" bind:this={listEl}>
        {#each recent as q, i (q.id)}
          <li>
            <button
              class:dupe={q.dupe}
              class:theirs={!!q.from_device}
              onclick={() => tapped(q)}
              onpointerdown={(e) => holdStart(e, q)}
              onpointermove={holdMove}
              onpointerup={holdEnd}
              onpointercancel={holdEnd}
              onpointerleave={holdEnd}
              oncontextmenu={(e) => {
                e.preventDefault();
                openHeld(q);
              }}
              title={q.from_device ? `Logged on ${q.from_device}: counted here, sent home from there` : "Tap to edit; hold for more"}
            >
              <span class="n muted">{view.qsos.length - recent.length + i + 1}</span>
              <span class="t mono muted">{hhmm(q.time)}z</span>
              <span class="b mono muted">{q.band}</span>
              <span class="c mono">{q.call}</span>
              {#if activation && q.rcvd_exch}<span class="p2p mono">{q.rcvd_exch}</span>{/if}
              {#if q.sent_rst || q.rcvd_rst}<span class="r mono muted">{q.sent_rst} {q.rcvd_rst}</span>{/if}
              {#if q.from_device}<span class="from muted">{q.from_device}</span>{/if}
            </button>
          </li>
        {:else}
          <li class="empty muted">No contacts yet. The first one's the hardest.</li>
        {/each}
      </ol>

      {#if said}<div class="said" aria-live="polite">{said}</div>{/if}
      {#if heardBy || skimmers}
        <button class="heard" onclick={() => (tab = "activation")} title="Who's heard you: in the Activation tab">
          <span aria-hidden="true">📣</span>
          {#if heardBy}
            Spotted {minsAgo(heardBy.time)}m ago by <b class="mono">{heardBy.spotter}</b> · {(heardBy.freq_khz / 1000).toFixed(3)}
            {heardBy.mode}{skimmers ? ` · ${skimmers} RBN` : ""}
          {:else}
            Heard by {skimmers} RBN skimmer{skimmers === 1 ? "" : "s"} lately
          {/if}
        </button>
      {/if}
      {#if held}
        <div class="sheet-back" role="presentation" onclick={() => (held = null)}></div>
        <div class="sheet" role="dialog" aria-label="Contact {held.call}">
          <p class="mono">
            <b>{held.call}</b> · {hhmm(held.time)}z · {held.band} {held.mode}{held.rcvd_exch && activation ? ` · ${held.rcvd_exch}` : ""}
          </p>
          <button
            onclick={() => {
              const q = held!;
              held = null;
              onedit(q);
            }}>Edit</button
          >
          <button class="del" class:arm={deleting} onclick={deleteHeld}>{deleting ? `Tap again to delete ${held.call}` : "Delete"}</button>
          <button onclick={() => (held = null)}>Cancel</button>
        </div>
      {/if}
      {#if undo}
        <div class="undo">
          <span>Logged <b class="mono">{undo.call}</b></span>
          <button onclick={undoLast}>Undo</button>
        </div>
      {/if}
      {#if help}
        <!-- Over the screen, scrolling, its ✕ always in sight: in the page, the list grew past the screen and pushed its
             Close (and the ⏱ that opened it) out of reach. A tap outside closes it too. -->
        <div class="sheet-back" role="presentation" onclick={() => (help = false)}></div>
        <div class="help" role="dialog" aria-label="Commands">
          <div class="helphead">
            <b>Commands: type one in the call box</b>
            <button type="button" class="helpclose" onclick={() => (help = false)} aria-label="Close">✕</button>
          </div>
          <dl>
            {#each FIELD_HELP as [what, does] (what)}<dt class="mono">{what}</dt><dd>{does}</dd>{/each}
          </dl>
          <button type="button" onclick={() => (help = false)}>Close</button>
        </div>
      {/if}

      <!-- The entry, docked at the foot, in thumb's reach (and just above the keyboard while typing). -->
      <form class="dock" bind:this={cardEl} onsubmit={log}>
        <div class="pills">
          <button type="button" class="pill" class:set={!!nextTime} onclick={() => (nextTime ? (nextTime = null) : (help = !help))} title={nextTime ? "Back to now" : "Commands"}>
            <span aria-hidden="true">⏱</span> {nextTime ? `${hhmm(nextTime)}z ×` : `${utc}z`}
          </button>
          <button type="button" class="pill" class:open={picker} onclick={() => (picker = !picker)} aria-expanded={picker}>
            <span aria-hidden="true">📻</span> {band} · {mode}{freqKhz ? ` · ${(freqKhz / 1000).toFixed(3)}` : ""}{power ? ` · ${power}W` : ""}
          </button>
          {#if operator}
            <button type="button" class="pill set" onclick={() => (operator = "")} title="Back to {view.setup.station.callsign || 'you'} at the radio">
              <span aria-hidden="true">👤</span> {operator} ×
            </button>
          {/if}
          {#if activation}
            <button type="button" class="pill" class:open={showRef} onclick={() => (p2p = !showRef)} aria-pressed={showRef}>
              <span aria-hidden="true">{pota ? "🌲" : "⛰"}</span> {pota ? "P2P" : "S2S"}
            </button>
          {/if}
          <button type="button" class="pill" class:open={more} onclick={() => (more = !more)} aria-pressed={more}>
            <span aria-hidden="true">📝</span> <span class="who">{name.trim() || "Name, note"}</span>
          </button>
        </div>

        {#if picker}
          <div class="picker">
            <div class="chips" role="radiogroup" aria-label="Band">
              {#each view.contest.bands as b (b)}
                <button type="button" role="radio" aria-checked={band === b} class:on={band === b} onclick={() => chooseBand(b)}>{b}</button>
              {/each}
            </div>
            <div class="chips" role="radiogroup" aria-label="Mode">
              {#each view.contest.modes as m (m)}
                <button type="button" role="radio" aria-checked={mode === m} class:on={mode === m} onclick={() => chooseMode(m)}>{m}</button>
              {/each}
            </div>
            <label class="freq">
              <span>kHz</span>
              <input
                class="mono"
                bind:value={freqText}
                inputmode="decimal"
                enterkeyhint="go"
                placeholder={radioKhz ? String(radioKhz) : "14285"}
                autocomplete="off"
                onfocus={() => (freqEditing = true)}
                onblur={freqChosen}
                onkeydown={(e) => e.key === "Enter" && (e.preventDefault(), (e.currentTarget as HTMLInputElement).blur())}
              />
            </label>
          </div>
        {/if}
        {#if more}
          <div class="row">
            <label class="grow"><span>Name</span><input bind:value={name} placeholder={shown?.known_name ?? ""} autocomplete="off" /></label>
            <label class="grow"><span>Comment</span><input bind:value={comment} autocomplete="off" /></label>
          </div>
        {/if}

        <div class="status" aria-live="polite">
          {#if error}
            <span class="bad">{error}</span>
          {:else if cmds}
            <span class="cmd">↵ {describeFieldCommands(cmds, new Date(now))}</span>
          {:else if severalCalls}
            <span class="cmd">↵ Log {severalCalls.length} contacts: {severalCalls.join(", ")}</span>
          {:else if shown}
            {#if shown.result.dupe}<span class="bad">Dupe: worked on {band} {mode} already</span>
            {:else if shown.previous.length}<span class="warn">Worked {shown.previous.length}× before</span>{/if}
            <!-- The name first: it's what you say back to them. -->
            {#if shown.known_name}<b>{shown.known_name}</b>{:else if ownQrz?.name}<b title="From QRZ.com">{ownQrz.name}</b>{/if}
            {#if country}<span>{country}</span>{/if}
            {#if qrzPlace}<span title="From QRZ.com">{qrzPlace}</span>{/if}
            {#if ownQrz?.grid}<span class="muted mono" title="Grid square, from QRZ.com">{ownQrz.grid}</span>{/if}
            {#if qrzError && qrzEnabled}<span class="muted" title="The QRZ.com lookup">{qrzError}</span>{/if}
            {#if shown.call_note}<span class="callnote" title="Your note about this station">📝 {shown.call_note}</span>{/if}
            {#if shown.result.distance_km != null}<span class="muted">{Math.round(shown.result.distance_km)} km</span>{/if}
            {#if shown.result.warning}<span class="warn">{shown.result.warning}</span>{/if}
          {:else}
            <span class="muted">{call ? " " : "A call, or a command (? for the list)"}</span>
          {/if}
        </div>

        <div class="entry">
          <label class="callbox">
            <span>Their call</span>
            <input
              bind:this={callInput}
              class="mono call"
              value={call}
              oninput={tidyCall}
              onfocus={numFocus}
              onblur={numBlur}
              autocapitalize="characters"
              autocomplete="off"
              autocorrect="off"
              spellcheck="false"
              enterkeyhint={enterNext ? "go" : "send"}
              onkeydown={callKey}
              placeholder="VK2ABC"
            />
          </label>
          <label class="rst">
            <span>Sent</span>
            <input bind:this={sentInput} class="mono" bind:value={sentRst} inputmode="numeric" placeholder={rst} autocomplete="off" />
          </label>
          <label class="rst">
            <span>Rcvd</span>
            <input class="mono" bind:value={rcvdRst} inputmode="numeric" placeholder={rst} autocomplete="off" />
          </label>
          {#if activation && showRef}
            <label class="refbox">
              <span>{pota ? "Their park" : "Summit"}</span>
              <input
                class="mono"
                value={theirRef}
                oninput={tidyRef}
                onfocus={numFocus}
                onblur={numBlur}
                autocapitalize="characters"
                autocomplete="off"
                spellcheck="false"
                enterkeyhint="send"
                placeholder={pota ? "AU-1961" : "VK2/HU-001"}
              />
            </label>
          {/if}
          <button type="submit" class="log" class:apply={!!cmds} disabled={!call.trim() || busy} aria-label={cmds ? "Apply" : "Log"}
            >{cmds ? (cmds.some((c) => c.kind === "spot") ? "Spot" : "Go") : severalCalls ? `×${severalCalls.length}` : "⬆"}</button
          >
        </div>
        {#if numRow && typing}
          <div class="numrow" role="group" aria-label="Numbers">
            {#each NUM_KEYS as k (k)}
              <button type="button" tabindex="-1" onpointerdown={(e) => numKey(e, k)}>{k}</button>
            {/each}
          </div>
        {/if}
      </form>
    </section>

    <section class="side" class:chatting={side === "chat"} aria-label={side === "spots" ? "Spots" : side === "map" ? "Map" : side === "chat" ? "Chat" : "Activation"}>
      <div class="seg">
        <button class:on={side === "activation"} onclick={() => (tab = "activation")}>Activation</button>
        <button class:on={side === "spots"} onclick={() => (tab = "spots")}>Spots</button>
        <button class:on={side === "map"} onclick={() => (tab = "map")}>Map</button>
        <button class:on={side === "chat"} onclick={() => (tab = "chat")}>Chat{#if chatMissed}<i class="badge">{chatMissed}</i>{/if}</button>
      </div>
      <div class="sidebody">
        {#if side === "map"}
          <div class="pad">
            {#if place}
              <PlaceMap latitude={place.latitude} longitude={place.longitude} label={place.label} {me} />
            {:else if placeChecked}
              <p class="muted">
                {sota && mine.length
                  ? `${mine[0]}: summits aren't put on the map until SOTA has approved QSOXchange using its summit list.`
                  : mine.length
                    ? `${mine.join(", ")}: no position known yet. With internet, Refresh details (in the Activation tab's park card, or the log setup) keeps it for the field.`
                    : "This log has no park, silo or summit to show."}
              </p>
            {/if}
          </div>
        {:else if side === "spots"}
          <div class="spotsfrom" role="radiogroup" aria-label="Which spots">
            <button role="radio" aria-checked={spotsFrom === "cluster"} class:on={spotsFrom === "cluster"} onclick={() => (spotsFrom = "cluster")}>DX cluster</button>
            <button role="radio" aria-checked={spotsFrom === "parks"} class:on={spotsFrom === "parks"} onclick={() => (spotsFrom = "parks")}>{sota ? "Summits & parks" : "Parks"}</button>
          </div>
          {#if spotsFrom === "cluster"}
            {#if clusterStatus}
              <ClusterPanel
                spots={clusterSpots}
                status={clusterStatus}
                qsos={view.qsos}
                onspot={workDx}
                onsettings={onsettings}
                myCall={view.setup.station.callsign}
                general={view.contest.general}
                locator={view.setup.station.locator}
                fill
              />
            {:else}
              <p class="muted pad">The DX cluster isn't set up: ⚙ › DX cluster.</p>
            {/if}
          {:else}
            <ParkSpots {band} worked={(r) => parksWorked.has(r)} onwork={workSpot} prefer={sota ? "SOTA" : pota ? "POTA" : undefined} logId={view.path} />
          {/if}
        {:else if side === "chat"}
          {#if !chatOn}
            <div class="pad">
              <p class="muted">
                {!stationCall.trim() ? "Set your callsign in the log's setup for chat." : "Chat is off. Turn it on in Settings › Chat to talk with other QSOXchange stations."}
              </p>
              <button onclick={onsettings}>Settings</button>
            </div>
          {/if}
        {:else if pota}
          <MySpots spots={mySpots} call={view.setup.station.callsign} error={heard.error} loaded={heard.loaded} {now} />
          <ActivationPanel {view} {radioKhz} {radioMode} {onpark} />
        {:else if sota}
          <SummitPanel {view} />
        {:else}
          <p class="muted pad">This log isn't a park or summit activation: start one with ＋.</p>
        {/if}
        <!-- Always there while chat is on, so it stays connected (and notifies) with another tab showing. -->
        {#if chatOn && chat}
          <div class="chatpane" class:gone={side !== "chat"}>
            <ChatPanel config={chat} call={stationCall} onmissed={(n) => (chatMissed = n)} />
          </div>
        {/if}
        {#if side === "activation"}
          {#if todos.length}
            <section class="todos" aria-label="Reminders">
              <h3>Reminders</h3>
              <ul>
                {#each todos as t, i (i)}
                  <li>
                    <label class:done={t.done}><input type="checkbox" bind:checked={t.done} /> {t.text}</label>
                  </li>
                {/each}
              </ul>
              {#if todos.some((t) => t.done)}<button onclick={() => (todos = todos.filter((t) => !t.done))}>Clear the ticked</button>{/if}
            </section>
          {/if}
          <div class="display">
            <b>Display</b>
            <div class="themes" role="radiogroup" aria-label="Theme">
              <button role="radio" aria-checked={theme.mode === "dark"} class:on={theme.mode === "dark"} onclick={() => setTheme("dark")}>☾ Dark</button>
              <button role="radio" aria-checked={theme.mode === "light"} class:on={theme.mode === "light"} onclick={() => setTheme("light")}
                >☀ Light, for bright sun</button
              >
            </div>
            <span class="sub">Size of everything</span>
            <div class="sizes" role="radiogroup" aria-label="Size">
              {#each TEXT_SIZES as [size, label] (label)}
                <button
                  role="radio"
                  aria-checked={textSize.choice === size}
                  class:on={textSize.choice === size}
                  style:font-size={typeof size === "number" ? `${0.85 * size}rem` : undefined}
                  onclick={() => setTextSize(size)}>{label}{size === "phone" && textSize.phone !== 1 ? ` (${Math.round(textSize.phone * 100)}%)` : ""}</button
                >
              {/each}
            </div>
            <span class="sub">Accent colour</span>
            <div class="accents" role="radiogroup" aria-label="Accent colour">
              {#each ACCENTS as [label, hue] (label)}
                <button
                  role="radio"
                  aria-checked={theme.hue === hue}
                  aria-label={label}
                  title={label}
                  class="swatch"
                  class:on={theme.hue === hue}
                  style:background={hue === null ? "hsl(35 100% 59%)" : `hsl(${hue} 70% 50%)`}
                  onclick={() => setHue(hue)}
                ></button>
              {/each}
            </div>
            <input
              class="hue"
              type="range"
              min="0"
              max="360"
              step="1"
              value={theme.hue ?? 35}
              aria-label="Accent colour, any shade"
              oninput={(e) => setHue(Number(e.currentTarget.value))}
            />
          </div>
          <label class="awake">
            <input type="checkbox" bind:checked={numRow} />
            <span><b>Number row under the call box</b>{" "}<span class="muted">while typing a call or a park: 1 to 0 and /, one tap each, with any keyboard. Gboard's own number row (Gboard › Preferences › Number row) can then stay off, which keeps the keyboard shorter.</span></span>
          </label>
          <label class="awake">
            <input type="checkbox" bind:checked={enterNext} />
            <span><b>Enter goes on to the reports</b>{" "}<span class="muted">after a call, rather than logging it: Enter in the last box logs. Space after a call goes on either way, and ⬆ always logs.</span></span>
          </label>
          <label class="awake">
            <input type="checkbox" bind:checked={awake} />
            <span><b>Keep the screen on</b>{" "}<span class="muted">while QSOXchange is in front: no unlocking between contacts. Off saves the battery.</span></span>
          </label>
        {/if}
        {#if side === "activation" && view.qsos.length}
          <div class="share">
            <div>
              <b>When you're done</b>
              <p class="muted">{shareWhat} Send them by email, save them to Drive, or open the upload page from there.</p>
              {#if shared}<p class="said-small">{shared}</p>{/if}
            </div>
            <div class="share-buttons">
              {#if POTA_UPLOAD_ALLOWED && potaParks.length}
                <button onclick={uploadPota} disabled={uploading || sharing} title="Send {potaParks.join(' and ')}'s files to pota.app, signed in as set in Integrations">{uploading ? "Uploading…" : "Upload to POTA"}</button>
              {/if}
              <button onclick={share} disabled={sharing || uploading}>{sharing ? "Getting them ready…" : "Share log files"}</button>
              <button class="second" onclick={sendBackup} disabled={sharing || uploading} title="A backup of the whole database to Drive, email or another phone, so it's not only on this phone">Send a backup…</button>
            </div>
          </div>
        {/if}
      </div>
    </section>
  </div>

  <!-- Out of the way while a call or park is typed: the keyboard's up, and the room is the log's. -->
  <nav class="tabs" class:typing aria-label="Show">
    <button class:on={tab === "log"} onclick={() => (tab = "log")}>Log</button>
    <button class:on={tab === "activation"} onclick={() => (tab = "activation")}>{activation ? "Activation" : "Info"}</button>
    <button class:on={tab === "spots"} onclick={() => (tab = "spots")}>Spots</button>
    <button class:on={tab === "map"} onclick={() => (tab = "map")}>Map</button>
    <button class:on={tab === "chat"} onclick={() => (tab = "chat")} aria-label={chatMissed ? `Chat, ${chatMissed} new` : "Chat"}
      >Chat{#if chatMissed}<i class="badge">{chatMissed}</i>{/if}</button
    >
  </nav>
</div>

<style>
  .field {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--fg);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left);
    -webkit-tap-highlight-color: transparent;
  }
  /* Android draws the page under its status bar and gesture bar, and doesn't always say how tall they are. */
  .field.mobile {
    padding-top: max(env(safe-area-inset-top), 28px);
  }
  .field.mobile .tabs {
    padding-bottom: max(env(safe-area-inset-bottom), 18px);
  }
  .field.mobile .main {
    padding-bottom: max(env(safe-area-inset-bottom), 18px);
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
    gap: 10px;
    padding: 8px 12px;
    background: var(--panel);
    border-bottom: 2px solid var(--accent);
  }
  .icon {
    min-width: 44px;
    min-height: 44px;
    font-size: 1.3rem;
    background: transparent;
    box-shadow: none;
    border: none;
    color: var(--fg);
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    line-height: 1.15;
  }
  .mycall {
    font-weight: 700;
    color: var(--accent);
    font-size: 1.05rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Bigger sizes (or a small phone) leave the header less room: the words go before anything overlaps. */
  header {
    container-type: inline-size;
  }
  .count {
    white-space: nowrap;
  }
  /* The word after the number ("to go", "today"): a space of its own, as a leading one in the markup is dropped. */
  .count .word {
    margin-left: 0.3em;
  }
  /* The countdown: tapped, the activation's pane, with each reference's count. */
  .togo {
    min-height: 44px;
    padding: 0 10px;
    border-radius: 10px;
    background: transparent;
    border: 1px solid var(--border);
    box-shadow: none;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .togo b {
    color: var(--accent);
    font-size: 1.25rem;
  }
  .togo.done {
    border-color: var(--ok);
  }
  .togo.done b {
    color: var(--ok);
  }
  @container (max-width: 380px) {
    .count .word {
      display: none;
    }
    header {
      gap: 6px;
      padding: 8px 6px;
    }
    header .icon {
      min-width: 40px;
    }
  }
  /* Tighter still (the biggest sizes): the clock goes from the header (the entry's ⏱ pill has it), for your call. */
  @container (max-width: 330px) {
    .utc {
      display: none;
    }
  }
  /* The log's rows keep the call whole: first the contact's number goes, then its band (the band pill has it). */
  .qsos {
    container-type: inline-size;
  }
  @container (max-width: 360px) {
    .qsos .n {
      display: none;
    }
    .qsos button {
      gap: 9px;
      padding: 6px 10px;
    }
  }
  @container (max-width: 300px) {
    .qsos .b {
      display: none;
    }
  }
  .refs {
    font-size: 0.85rem;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .refs .more {
    color: var(--accent);
  }
  .count {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .count b {
    color: var(--fg);
    font-size: 1.1rem;
  }
  .utc {
    padding: 4px 8px;
    background: var(--readout-bg);
    color: var(--readout-fg);
    border-radius: var(--radius);
    box-shadow: var(--readout-inset);
    font-size: 1.05rem;
  }
  .utc small {
    color: var(--readout-dim);
  }
  .notice {
    padding: 6px 12px;
    font-size: 0.9rem;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
  }
  .notice.error {
    color: var(--bad);
  }

  .body {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
  }
  .main,
  .side {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  /* A phone shows one pane at a time. */
  .field[data-tab="log"] .side,
  .field:not([data-tab="log"]) .main {
    display: none;
  }
  .side .seg {
    display: none;
  }

  .row {
    display: flex;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.75rem;
    color: var(--label);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    min-width: 0;
  }
  label input {
    font-size: 1.15rem;
    padding: 10px;
    min-height: 48px;
    width: 100%;
    box-sizing: border-box;
    border-radius: 8px;
    text-transform: none;
    letter-spacing: normal;
  }
  .callbox {
    flex: 3;
  }
  .refbox {
    flex: 2;
  }
  input.call {
    font-size: 1.7rem;
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .rst {
    flex: 1;
  }
  .freq {
    flex: 1.6;
  }
  .grow {
    flex: 1;
  }
  .status {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    min-height: 1.4em;
    font-size: 0.95rem;
  }
  .bad {
    color: var(--bad);
    font-weight: 600;
  }
  .warn {
    color: var(--warn);
  }
  .chips {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    padding-bottom: 2px;
  }
  .chips button {
    flex: none;
    min-height: 40px;
    padding: 0 14px;
    border-radius: 20px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
    font-size: 0.95rem;
  }
  .chips button.on {
    background: var(--primary);
    border-color: var(--primary-border);
    color: var(--primary-fg);
    font-weight: 700;
  }

  .cmd {
    color: var(--accent);
    font-weight: 600;
  }
  .help button {
    min-height: 40px;
    min-width: 40px;
    background: transparent;
    box-shadow: none;
    border: none;
    color: inherit;
    font-size: 1.1rem;
  }
  .help {
    position: fixed;
    left: 8px;
    right: 8px;
    /* Clear of the status and gesture bars, as the field view is (the WebView may not report them). */
    top: calc(8px + max(env(safe-area-inset-top), 28px));
    bottom: calc(8px + max(env(safe-area-inset-bottom), 18px));
    z-index: 41;
    overflow-y: auto;
    padding: 0 14px 10px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .helphead {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 0;
    background: var(--panel);
  }
  .help .helpclose {
    min-width: 48px;
    min-height: 48px;
    font-size: 1.3rem;
    color: var(--fg);
  }
  .help dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 0 0 4px;
  }
  .help dt {
    color: var(--accent);
    white-space: nowrap;
  }
  .help dd {
    margin: 0;
  }
  .help button {
    color: var(--muted);
    font-size: 0.95rem;
  }
  .share {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 10px 0 0;
    padding: 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .share button.second {
    background: var(--panel-2);
    color: var(--fg);
    border: 1px solid var(--border);
  }
  .share-buttons {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .share p {
    margin: 4px 0 0;
    font-size: 0.9rem;
  }
  .share button {
    min-height: 48px;
    border-radius: 8px;
    font-weight: 700;
    background: var(--primary);
    border: 1px solid var(--primary-border);
    color: var(--primary-fg);
  }
  .display {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 10px 0 0;
    padding: 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .themes,
  .spotsfrom {
    display: flex;
    gap: 8px;
  }
  .spotsfrom {
    margin: 8px 10px;
  }
  .spotsfrom button {
    flex: 1;
    min-height: 44px;
    border-radius: 8px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
    font-weight: 600;
  }
  .spotsfrom button.on {
    background: var(--primary);
    border-color: var(--primary-border);
    color: var(--primary-fg);
  }
  .themes button {
    flex: 1;
    min-height: 44px;
    border-radius: 8px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
    font-weight: 600;
  }
  .themes button.on {
    background: var(--primary);
    border-color: var(--primary-border);
    color: var(--primary-fg);
  }
  .sub {
    font-size: 0.8rem;
    color: var(--muted);
    margin-bottom: -4px;
  }
  .sizes {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .sizes button {
    min-height: 44px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
    box-shadow: none;
  }
  .sizes button.on {
    background: var(--primary);
    border-color: var(--primary-border);
    color: var(--primary-fg);
    font-weight: 700;
  }
  .accents {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }
  .swatch {
    width: 40px;
    height: 40px;
    min-height: 0;
    padding: 0;
    border-radius: 50%;
    border: 2px solid var(--border);
    box-shadow: none;
  }
  .swatch.on {
    border-color: var(--fg);
    box-shadow: 0 0 0 3px var(--accent);
  }
  .hue {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 14px;
    margin: 4px 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: linear-gradient(to right, hsl(0 90% 55%), hsl(60 90% 55%), hsl(120 70% 45%), hsl(180 80% 45%), hsl(240 85% 62%), hsl(300 80% 55%), hsl(360 90% 55%));
  }
  .hue::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 2px solid var(--fg);
    background: var(--accent);
    box-shadow: 0 0 4px rgb(0 0 0 / 0.6);
  }
  .awake {
    display: flex;
    flex-direction: row;
    gap: 12px;
    align-items: flex-start;
    margin: 10px 0 0;
    padding: 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 0.9rem;
    text-transform: none;
    letter-spacing: normal;
    color: var(--fg);
  }
  .awake input {
    width: 24px;
    height: 24px;
    min-height: 0;
    flex: none;
  }
  .said-small {
    color: var(--ok);
  }
  .said {
    padding: 8px 12px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .b {
    width: 3em;
    font-size: 0.9rem;
  }
  .said,
  .undo,
  .heard {
    margin: 6px 10px 0;
  }
  /* Spotted lately: you're being heard. */
  .heard {
    display: block;
    text-align: left;
    padding: 8px 12px;
    min-height: 40px;
    background: var(--panel-2);
    border: 1px solid var(--ok);
    border-radius: 8px;
    color: var(--fg);
    font-size: 0.9rem;
  }
  /* A contact held down: its menu, from the foot of the screen. */
  .sheet-back {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: rgb(0 0 0 / 0.4);
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 41;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px calc(16px + env(safe-area-inset-bottom));
    background: var(--panel);
    border-top: 1px solid var(--border);
    border-radius: 14px 14px 0 0;
  }
  .sheet p {
    margin: 0 0 4px;
    text-align: center;
  }
  .sheet button {
    min-height: 52px;
    font-size: 1.05rem;
    border-radius: 10px;
  }
  .sheet .del {
    color: var(--bad);
    border-color: var(--bad);
  }
  .sheet .del.arm {
    background: var(--bad);
    color: #fff;
    font-weight: 700;
  }
  .todos {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .todos h3 {
    margin: 0;
    font-size: 0.95rem;
  }
  .todos ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* Not the entry's labels (a word in capitals over its box): a tick box, then the reminder, as typed. */
  .todos ul label {
    display: flex;
    flex-direction: row;
    justify-content: flex-start;
    gap: 10px;
    align-items: center;
    min-height: 40px;
    text-align: left;
    text-transform: none;
    letter-spacing: normal;
    font-size: 1rem;
    font-weight: 400;
    color: var(--fg);
  }
  .todos ul label.done {
    color: var(--muted);
    text-decoration: line-through;
  }
  .todos input {
    width: 22px;
    height: 22px;
    min-height: 0;
    flex: none;
  }
  .todos button {
    align-self: flex-start;
  }
  /* The entry at the foot: pills, what's known of the call, and the boxes with the Log button. */
  .dock {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px 12px;
    background: color-mix(in srgb, var(--accent) 14%, var(--panel));
    border-top: 2px solid var(--accent);
  }
  .pills {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .pills::-webkit-scrollbar {
    display: none;
  }
  .pill {
    flex: none;
    min-height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 30%, var(--panel-2));
    border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
    color: var(--fg);
    font-size: 0.95rem;
    font-weight: 600;
    box-shadow: none;
    white-space: nowrap;
  }
  .pill.open {
    background: var(--primary);
    color: var(--primary-fg);
  }
  .pill.set {
    border-color: var(--warn);
    color: var(--warn);
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .picker .freq {
    max-width: 12em;
  }
  .entry {
    display: flex;
    gap: 8px;
    align-items: flex-end;
  }
  /* A phone held upright: their park has a line of its own under the call. Beside it, neither had room to be read. */
  .dock {
    container-type: inline-size;
  }
  @container (max-width: 400px) {
    .entry {
      flex-wrap: wrap;
    }
    .entry .refbox {
      order: 1;
      flex: 1 0 100%;
    }
    /* A little shorter, for more of the log and the line with their name. */
    .entry label input {
      height: 42px;
      min-height: 0;
    }
    .entry .log {
      width: 48px;
      height: 48px;
    }
  }
  /* The name on its button, cut short rather than crowding the band and time beside it. */
  .pill .who {
    display: inline-block;
    max-width: 9em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    vertical-align: bottom;
  }
  nav.tabs.typing {
    display: none;
  }
  .numrow {
    display: grid;
    grid-template-columns: repeat(11, 1fr);
    gap: 4px;
    margin-top: 6px;
  }
  .numrow button {
    min-height: 38px;
    padding: 0;
    font: inherit;
    font-size: 1.05rem;
    font-weight: 700;
    border-radius: 6px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--fg);
    touch-action: manipulation;
  }
  .numrow button:active {
    background: var(--hover);
  }
  .entry .rst {
    flex: 0 0 3.6em;
  }
  .entry .rst input {
    padding: 10px 6px;
    text-align: center;
  }
  /* The report a blank box logs (59, or 599), as plain as one typed: it's what will be sent. */
  .entry .rst input::placeholder {
    color: inherit;
    opacity: 1;
  }
  .log {
    flex: none;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    font-size: 1.5rem;
    font-weight: 800;
    background: var(--primary);
    border: 1px solid var(--primary-border);
    color: var(--primary-fg);
    box-shadow: none;
  }
  .log:disabled {
    opacity: 0.45;
  }
  .log.apply {
    font-size: 0.95rem;
    background: var(--panel-2);
    color: var(--accent);
    border-color: var(--accent);
  }
  .undo {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    background: var(--highlight);
    border: 1px solid var(--accent);
    border-radius: 8px;
  }
  .undo button {
    min-height: 40px;
    padding: 0 16px;
    background: transparent;
    border: 1px solid var(--accent);
    color: var(--accent);
    border-radius: 6px;
    font-weight: 700;
  }

  .qsos {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .qsos li + li {
    border-top: 1px solid var(--border);
  }
  .qsos button {
    display: flex;
    align-items: baseline;
    gap: 12px;
    width: 100%;
    /* Held down for its menu: no text picked up, no phone's own menu. */
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    min-height: 40px;
    padding: 6px 14px;
    background: var(--panel);
    border: none;
    color: var(--fg);
    text-align: left;
    font-size: 1rem;
  }
  .qsos button:active {
    background: var(--hover);
  }
  /* Another field logger's contact, shared in the field: counted, but that device's. */
  .qsos button.theirs {
    opacity: 0.65;
  }
  .qsos .from {
    font-size: 0.75rem;
    font-style: italic;
    white-space: nowrap;
  }
  .qsos button.dupe .c {
    text-decoration: line-through;
    color: var(--muted);
  }
  .n {
    width: 2.2em;
    text-align: right;
    font-size: 0.8rem;
  }
  .c {
    font-weight: 700;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .r {
    font-size: 0.85rem;
  }
  .p2p {
    font-size: 0.8rem;
    color: var(--ok);
  }
  .empty {
    padding: 24px 12px;
    text-align: center;
    background: var(--panel);
  }
  .pad {
    padding: 16px;
  }

  .tabs {
    display: flex;
    background: var(--panel);
    border-top: 1px solid var(--border);
    padding-bottom: env(safe-area-inset-bottom);
  }
  .tabs button,
  .seg button {
    flex: 1;
    min-height: 52px;
    background: transparent;
    border: none;
    color: var(--muted);
    font-size: 0.95rem;
    font-weight: 600;
    border-top: 3px solid transparent;
  }
  /* Chat: the pane doesn't scroll as a whole; the messages do, with the box to write in kept at the foot. */
  .side.chatting {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .side.chatting .sidebody {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* Chat: the panel fills the pane, and is kept (connected) but not shown on the other tabs. */
  .chatpane {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    height: 100%;
  }
  .chatpane.gone {
    display: none;
  }
  .chatpane > :global(section) {
    flex: 1;
    border-radius: 0;
  }
  .badge {
    display: inline-block;
    min-width: 1.3em;
    margin-left: 5px;
    padding: 0 5px;
    border-radius: 9px;
    background: var(--bad);
    color: #fff;
    font-size: 0.72rem;
    font-style: normal;
    line-height: 1.35;
    vertical-align: 1px;
  }
  .tabs button.on,
  .seg button.on {
    color: var(--accent);
    border-top-color: var(--accent);
  }

  /* A tablet (or a phone on its side, wide enough): the log and the side pane together, no tab bar. */
  /* A tablet, upright (an 800 dp wide one, a 10-inch) or on its side: the log and a pane side by side. */
  @media (min-width: 760px) {
    .body {
      grid-template-columns: minmax(0, 1fr) minmax(320px, 40%);
    }
    .field .main,
    .field .side {
      display: block;
    }
    .main {
      display: flex !important;
    }
    .side {
      border-left: 1px solid var(--border);
      display: flex !important;
      flex-direction: column;
    }
    .side .seg {
      display: flex;
      position: sticky;
      top: 0;
      background: var(--panel);
      border-bottom: 1px solid var(--border);
      z-index: 1;
    }
    .sidebody {
      padding: 8px;
    }
    .tabs {
      display: none;
    }
  }
  .callnote {
    color: var(--accent);
    font-style: italic;
  }
</style>
