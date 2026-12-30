<script lang="ts" module>
  import { POTA_UPLOAD_ALLOWED } from "$lib/pota";
  export type SettingsSection =
    | "radio"
    | "rotator"
    | "antenna"
    | "keyer"
    | "country"
    | "scp"
    | "lists"
    | "qrz"
    | "clublog"
    | "confirm"
    | "cluster"
    | "chat"
    | "weather"
    | "wsjtx"
    | "backup"
    | "lotw"
    | "eqsl"
    | "pnp"
    | "pota"
    | "connections"
    | "devices";
  /** The tabs for the station's equipment: drawn by the Settings window's caller (they connect as well as save). */
  export type DeviceTab = "radio" | "rotator" | "antenna" | "keyer";
  export const isDevice = (s: string): s is DeviceTab => s === "radio" || s === "rotator" || s === "antenna" || s === "keyer";
  /** The online services, together under one tab. */
  export type Integration = "qrz" | "clublog" | "lotw" | "eqsl" | "pnp" | "pota";
  export const INTEGRATIONS: [Integration, string][] = [
    ["qrz", "QRZ.com · HamQTH"],
    ["clublog", "Club Log"],
    ["lotw", "LoTW"],
    ["eqsl", "eQSL"],
    ["pnp", "ParksnPeaks"],
    // pota.app's login: only once POTA has approved uploading (see $lib/pota).
    ...(POTA_UPLOAD_ALLOWED ? ([["pota", "POTA"]] as [Integration, string][]) : []),
  ];
  export const isIntegration = (s: string): s is Integration => INTEGRATIONS.some(([id]) => id === s);
  /** The Settings window's tabs, after Log setup: the integrations share one. */
  export type SettingsTab = Exclude<SettingsSection, Integration> | "integrations";
  export const SECTIONS: [SettingsTab, string][] = [
    ["radio", "Radio"],
    ["rotator", "Rotator"],
    ["antenna", "Antenna"],
    ["keyer", "Keyer"],
    ["integrations", "Integrations"],
    ["confirm", "Confirmations"],
    ["cluster", "DX cluster"],
    ["chat", "Chat"],
    ["weather", "Weather alerts"],
    ["wsjtx", "WSJT-X"],
    ["backup", "Backups"],
    ["country", "Country file"],
    ["scp", "Check partial"],
    ["lists", "Code and park lists"],
    ["connections", "Connections"],
    ["devices", "Other devices"],
  ];
</script>

<script lang="ts">
  import { autoFetch, setAutoFetch } from "$lib/autofetch.svelte";
  import { saveStormPrefs, storm, stormPrefs } from "$lib/stormwatch.svelte";
  import { LIGHTNING_ALLOWED } from "$lib/lightning";
  import { guard, protectStation, restoreStation } from "$lib/protect.svelte";
  import ProtectIcon from "./ProtectIcon.svelte";
  import { onMount, untrack } from "svelte";
  import { ping } from "$lib/ping";
  import { FILTER_BANDS, FILTER_MODES, HF_BANDS, MICROWAVE_ID } from "$lib/spotfilter";
  import { open, save as saveDialog, ask } from "@tauri-apps/plugin-dialog";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
  import { isMobile } from "$lib/platform";
  import { api, dateTimeText, errorText, zoneLabel, type BackupConfig, type BackupStatus, type CloudStatus, type AdifFolderStatus, type ChatConfig, type ClubLogConfig, type ClusterConfig, type CodeListStatus, type ConnectionEntry, type LogView, type LotwConfig, type MergeSummary, type CtyStatus, type EqslConfig, type PotaConfig, type PotaJob, type ProtectAct, type ProtectConfig, PROTECT_DEFAULTS, type QrzConfig, type ScpStatus, type WsjtxConfig, type WsjtxStatus, WSJTX_STATUS_EVENT } from "$lib/api";
  import { listen } from "@tauri-apps/api/event";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";

  let {
    section,
    qrz = $bindable(),
    cluster = $bindable(),
    clublog = $bindable(),
    chat = $bindable(),
    wsjtx = $bindable(),
    backup = $bindable(),
    lotw = $bindable(),
    eqsl = $bindable(),
    pnp = $bindable({ user_id: "", api_key: "" }),
    pota: potaLogin = $bindable({ username: "", password: "" }),
    protect = $bindable(structuredClone(PROTECT_DEFAULTS)),
    stationCall,
    logOpen,
    onlogchange,
    onctychange,
    oncodeschange,
  }: {
    /** Which settings to show. */
    section: SettingsSection;
    qrz: QrzConfig;
    cluster: ClusterConfig;
    clublog: ClubLogConfig;
    chat: ChatConfig;
    wsjtx: WsjtxConfig;
    backup: BackupConfig;
    lotw: LotwConfig;
    eqsl: EqslConfig;
    /** ParksnPeaks (not in the setup guide). */
    pnp?: { user_id: string; api_key: string };
    /** pota.app's login (shown only once POTA has approved uploading). */
    pota?: PotaConfig;
    /** The station's power and antennas, switched off when a storm comes (Weather alerts, on a computer). */
    protect?: ProtectConfig;
    /** Logs in to the cluster when no cluster callsign is set. */
    stationCall: string;
    /** Confirmations can only be fetched into an open log. */
    logOpen: boolean;
    /** Confirmations were fetched into the log. */
    onlogchange: (view: LogView) => void;
    /** A new country file was loaded. */
    onctychange?: () => void;
    /** A new code list (e.g. Shire.db3) was loaded. */
    oncodeschange?: () => void;
  } = $props();

  /** Which online-log action is running, and what the last one said. */
  let syncBusy = $state("");
  let syncMessage = $state<Record<string, { text: string; bad: boolean }>>({});

  // ---- Protecting the station when a storm comes (Weather alerts). ----
  const ACTS: [ProtectAct, string][] = [
    ["off", "Don't"],
    ["ask", "Ask me (a button on the warning)"],
    ["auto", "Do it by itself when the storm is close"],
  ];
  /** Each Antenna Genius's antennas, once read (by its place in the list): their names for where to switch to. */
  let switchAntennas = $state<Record<number, { id: number; name: string }[]>>({});
  /** What each switch last said (by its place in the list). */
  let switchSaid = $state<Record<number, { text: string; bad: boolean }>>({});
  let plugSaid = $state<{ text: string; bad: boolean } | null>(null);
  let protectBusy = $state("");
  const protectNow = () => $state.snapshot(protect) as ProtectConfig;
  const radio = (port: number) => (port === 2 ? "B" : "A");
  function addSwitch() {
    protect.switches.push({ ...PROTECT_DEFAULTS.genius });
  }
  function removeSwitch(i: number) {
    protect.switches.splice(i, 1);
    switchSaid = {};
    switchAntennas = {};
  }
  async function switchRead(i: number) {
    const sw = protectNow().switches[i];
    protectBusy = `${i}-read`;
    try {
      if (sw.kind === "ultima") {
        const u = await api.protectUltimaRead(sw);
        const parts = [
          `port ${u.port || "changing"}${u.auto ? " (automatic)" : ""}`,
          u.band && `band ${u.band}`,
          u.radio && `radio ${u.radio}`,
          u.swr != null && `SWR ${u.swr.toFixed(2)}`,
          (u.ptt || u.rf) && "transmitting",
        ].filter(Boolean);
        switchSaid[i] = { text: `UltimaRF: ${parts.join(", ")}${u.fault ? ": a fault is active, clear it on the controller" : ""}`, bad: u.fault };
      } else {
        const r = await api.protectGeniusRead(sw);
        switchAntennas[i] = r.antennas;
        const name = (id: number) => r.antennas.find((a) => a.id === id)?.name ?? `antenna ${id}`;
        const ports = r.ports.map(
          (p) => `radio ${radio(p.port)} on ${p.rxant ? name(p.rxant) : "no antenna"}${p.auto ? " (following the band)" : ""}${p.tx ? ", transmitting" : ""}`,
        );
        switchSaid[i] = { text: `Antenna Genius ${r.version}: ${ports.join("; ")}`, bad: false };
      }
    } catch (e) {
      switchSaid[i] = { text: errorText(e), bad: true };
    }
    protectBusy = "";
  }
  /** One switch disconnected or put back, from its own buttons. */
  async function switchOne(i: number, disconnect: boolean) {
    protectBusy = `${i}-${disconnect ? "off" : "on"}`;
    try {
      switchSaid[i] = { text: await api.protectGeniusSwitch(protectNow().switches[i], disconnect), bad: false };
    } catch (e) {
      switchSaid[i] = { text: errorText(e), bad: true };
    }
    protectBusy = "";
  }
  /** The plugs, a row each: kept as the addresses separated by commas. */
  let plugRows = $state<string[]>(untrack(() => {
    const list = protect.plug.addresses.split(/[\s,;]+/).filter(Boolean);
    return list.length ? list : [""];
  }));
  const plugsChanged = () => (protect.plug.addresses = plugRows.map((a) => a.trim()).filter(Boolean).join(", "));
  async function plugRead() {
    protectBusy = "plug-read";
    try {
      const plugs = await api.protectPlugRead(protectNow().plug);
      plugSaid = { text: plugs.map((p) => `${p.name || p.address}: ${p.on ? "on" : "off"}`).join(" · "), bad: false };
    } catch (e) {
      plugSaid = { text: errorText(e), bad: true };
    }
    protectBusy = "";
  }
  async function plugSwitch(on: boolean) {
    if (!on && !(await ask("Switch the station's power off now?", { title: "Power off", kind: "warning", okLabel: "Power off" }))) return;
    protectBusy = on ? "plug-on" : "plug-off";
    const which = { antennas: false, power: true };
    await (on ? restoreStation : protectStation)(protectNow(), which);
    plugSaid = { text: guard.said, bad: guard.bad };
    protectBusy = "";
  }
  let scp = $state<ScpStatus | null>(null);
  let scpBusy = $state(false);
  let scpMessage = $state("");
  let scpError = $state(false);
  let cty = $state<CtyStatus | null>(null);
  let ctyBusy = $state(false);
  let ctyMessage = $state("");
  let ctyError = $state(false);
  let lists = $state<CodeListStatus[]>([]);
  let listBusy = $state("");
  let listMessage = $state<Record<string, { text: string; bad: boolean }>>({});
  let loginBusy = $state<"" | "test" | "jobs">("");
  let potaSaid = $state("");
  let potaBad = $state(false);
  let potaList = $state<PotaJob[]>([]);
  async function potaTest() {
    loginBusy = "test";
    try {
      potaSaid = await api.potaTest({ username: potaLogin.username.trim(), password: potaLogin.password });
      potaBad = false;
    } catch (e) {
      potaSaid = errorText(e);
      potaBad = true;
    } finally {
      loginBusy = "";
    }
  }
  async function potaJobs() {
    loginBusy = "jobs";
    try {
      potaList = await api.potaJobs();
      potaSaid = potaList.length ? "" : "No uploads on pota.app yet";
      potaBad = false;
    } catch (e) {
      potaSaid = errorText(e);
      potaBad = true;
    } finally {
      loginBusy = "";
    }
  }
  let testBusy = $state(false);
  let testMessage = $state("");
  let testError = $state(false);

  let wsjtxStatus = $state<WsjtxStatus | null>(null);

  /** Clusters everyone can choose from; the operator adds their own (kept in `cluster.nodes`). */
  const KNOWN_CLUSTERS: { node: string; name: string }[] = [
    { node: "hrd.wa9pie.net:8000", name: "HRD cluster (WA9PIE)" },
    { node: "gate.vk5gr.id.au:7300", name: "VK5GR cluster (Australia)" },
  ];
  const ADD_CLUSTER = "+add";
  /** The cluster chosen, as "host:port". */
  let clusterNode = $derived(`${cluster.host.trim()}:${cluster.port}`);
  /** The operator's own clusters: those added, and the one in use if it isn't listed. */
  let ownClusters = $derived.by(() => {
    const own = (cluster.nodes ?? []).filter((n) => !KNOWN_CLUSTERS.some((k) => k.node === n));
    if (cluster.host.trim() && !KNOWN_CLUSTERS.some((k) => k.node === clusterNode) && !own.includes(clusterNode)) own.push(clusterNode);
    return own;
  });
  let addingCluster = $state(false);
  let newClusterHost = $state("");
  let newClusterPort = $state(7300);
  let newClusterProblem = $state("");

  function chooseCluster(value: string) {
    if (value === ADD_CLUSTER) {
      addingCluster = true;
      newClusterHost = "";
      newClusterPort = 7300;
      newClusterProblem = "";
      return;
    }
    addingCluster = false;
    const at = value.lastIndexOf(":");
    cluster.host = value.slice(0, at);
    cluster.port = Number(value.slice(at + 1));
  }

  function addCluster() {
    const host = newClusterHost.trim().replace(/^telnet:\/\//i, "");
    const port = Math.round(Number(newClusterPort));
    if (!/^[a-z0-9.-]+$/i.test(host)) {
      newClusterProblem = "Type the cluster's address, e.g. dxc.example.org";
      return;
    }
    if (!(port >= 1 && port <= 65535)) {
      newClusterProblem = "The port is a number from 1 to 65535";
      return;
    }
    const node = `${host}:${port}`;
    if (!KNOWN_CLUSTERS.some((k) => k.node === node) && !(cluster.nodes ?? []).includes(node)) cluster.nodes = [...(cluster.nodes ?? []), node];
    cluster.host = host;
    cluster.port = port;
    addingCluster = false;
  }

  /** Take the chosen cluster off the list, and go back to the first known one. */
  function removeCluster() {
    cluster.nodes = (cluster.nodes ?? []).filter((n) => n !== clusterNode);
    chooseCluster(KNOWN_CLUSTERS[0].node);
  }

  /** The connection log, newest first, kept fresh while it's showing. */
  let connections = $state<ConnectionEntry[]>([]);
  let connectionsCopied = $state(false);
  const SERVICE_NAMES: Record<string, string> = { cluster: "DX cluster", rbn: "RBN", psk: "PSK Reporter", chat: "Chat" };
  $effect(() => {
    if (section !== "connections") return;
    const load = () => api.connectionLog().then((all) => (connections = all.reverse())).catch(() => {});
    load();
    const timer = setInterval(load, 2000);
    return () => clearInterval(timer);
  });
  /** When, in UTC: the time today, else the date too. */
  function whenText(iso: string): string {
    const t = new Date(iso);
    const today = new Date().toISOString().slice(0, 10) === iso.slice(0, 10);
    return today ? t.toISOString().slice(11, 19) : `${iso.slice(0, 10)} ${t.toISOString().slice(11, 19)}`;
  }
  async function copyConnections() {
    const text = [...connections]
      .reverse()
      .map((e) => `${e.time.slice(0, 19).replace("T", " ")}Z  ${SERVICE_NAMES[e.service] ?? e.service}  ${e.ok ? "ok  " : "FAIL"}  ${e.text}`)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      connectionsCopied = true;
      setTimeout(() => (connectionsCopied = false), 2000);
    } catch {
      // Not copied: the list is still there to read.
    }
  }
  let backupStatus = $state<BackupStatus | null>(null);
  let backupBusy = $state(false);
  let backupMessage = $state<{ text: string; bad: boolean } | null>(null);

  // The backup folder and count as the settings being edited would have them.
  $effect(() => {
    const cfg = $state.snapshot(backup) as BackupConfig;
    if (section !== "backup") return;
    const timer = setTimeout(() => api.backupStatus(cfg).then((s) => (backupStatus = s)).catch(() => {}), 200);
    return () => clearTimeout(timer);
  });

  // How the saved ADIF folders are doing, while the page is up.
  let adifStatus = $state<AdifFolderStatus[]>([]);
  $effect(() => {
    if (section !== "backup") return;
    const look = () => api.adifBackupStatus().then((s) => (adifStatus = s)).catch(() => {});
    look();
    const timer = setInterval(look, 2000);
    return () => clearInterval(timer);
  });

  async function addAdifFolder() {
    const dir = await open({ directory: true, multiple: false, title: "Folder for an ADIF backup" });
    if (typeof dir === "string" && !backup.adif_folders.includes(dir)) backup.adif_folders.push(dir);
  }

  function adifFolderState(folder: string): { text: string; bad: boolean } {
    const s = adifStatus.find((x) => x.folder === folder.trim());
    if (!s) return { text: "Starts when you save", bad: false };
    if (s.error) return { text: `Failing: ${s.error}`, bad: true };
    return { text: s.last_ok ? `Last written ${dateTimeText(s.last_ok)} (${zoneLabel()})` : "Nothing written yet", bad: false };
  }

  async function backUpNow() {
    backupBusy = true;
    backupMessage = null;
    try {
      const path = await api.backupNow();
      backupMessage = { text: `Backed up to ${path}`, bad: false };
      backupStatus = await api.backupStatus($state.snapshot(backup) as BackupConfig);
    } catch (e) {
      backupMessage = { text: errorText(e), bad: true };
    } finally {
      backupBusy = false;
    }
  }

  /** On a phone: the newest backup to another app (Drive, email), by the share sheet. */
  async function shareBackup() {
    backupBusy = true;
    backupMessage = null;
    try {
      const name = await api.backupShare();
      backupMessage = { text: `Sent ${name}: choose Drive (or email, or another phone) to keep it off this phone.`, bad: false };
    } catch (e) {
      backupMessage = { text: errorText(e), bad: true };
    } finally {
      backupBusy = false;
    }
  }

  /** Where TQSL is, as the settings being edited would find it. */
  let tqslFound = $state<string | null | undefined>(undefined);
  $effect(() => {
    const path = lotw.tqsl_path;
    if (section !== "lotw") return;
    const timer = setTimeout(() => api.lotwTqsl(path).then((p) => (tqslFound = p)).catch(() => (tqslFound = null)), 200);
    return () => clearTimeout(timer);
  });

  async function chooseTqsl() {
    const path = await open({ multiple: false, directory: false, title: "Where is TQSL?" });
    if (typeof path === "string") lotw.tqsl_path = path;
  }

  /** Each provider's mark, beside its name. */
  const CLOUD_LOGOS: Record<string, string> = {
    onedrive:
      '<svg viewBox="0 0 24 16" aria-hidden="true"><path fill="#0364B8" d="M9.6 2.6a6.2 6.2 0 0 1 10.3 3.3 4.6 4.6 0 0 1 .4 9.1H5.2a4.6 4.6 0 0 1-1-9.1 5.7 5.7 0 0 1 5.4-3.3z"/><path fill="#28A8EA" d="M9.6 2.6a6.2 6.2 0 0 1 10.3 3.3A4.6 4.6 0 0 1 24 10.4 4.6 4.6 0 0 1 20.3 15H11z" opacity=".85"/></svg>',
    dropbox:
      '<svg viewBox="0 0 43 40" aria-hidden="true"><path fill="#0061FF" d="M12.5 0 0 8.1l8.6 6.9 12.6-7.8zM0 21.9l12.5 8.2 8.7-7.3-12.6-7.8zm21.2.9 8.8 7.3 12.4-8.1-8.6-6.9zm21.2-14.7L30 0l-8.8 7.3 12.6 7.8zM21.3 24.4l-8.8 7.3-3.7-2.5V32l12.5 7.5L33.8 32v-2.8l-3.8 2.5z"/></svg>',
  };

  // Cloud backups: the account, kept fresh while the section is open (an upload may be under way).
  let cloud = $state<CloudStatus | null>(null);
  let cloudBusy = $state(false);
  let cloudMessage = $state<{ text: string; bad: boolean } | null>(null);
  $effect(() => {
    if (section !== "backup") return;
    const look = () => api.cloudStatus().then((s) => (cloud = s)).catch(() => {});
    look();
    const timer = setInterval(look, 3000);
    return () => clearInterval(timer);
  });
  async function cloudDo(what: () => Promise<CloudStatus | void>, done: string) {
    cloudBusy = true;
    cloudMessage = null;
    try {
      const s = await what();
      if (s) cloud = s;
      else cloud = await api.cloudStatus();
      if (done) cloudMessage = { text: done, bad: false };
    } catch (e) {
      cloudMessage = { text: errorText(e), bad: true };
    } finally {
      cloudBusy = false;
    }
  }

  // All of QSOXchange's settings in one file, with the window's own preferences (kept in its storage, under qsox…).
  let settingsMessage = $state<{ text: string; bad: boolean } | null>(null);
  async function saveSettingsFile() {
    settingsMessage = null;
    const day = new Date().toISOString().slice(0, 10);
    const path = await saveDialog({ title: "Save your QSOXchange settings", defaultPath: `QSOXchange settings ${day}.zip`, filters: [{ name: "QSOXchange settings", extensions: ["zip"] }] });
    if (!path) return;
    try {
      const prefs: Record<string, string> = {};
      try {
        for (let i = 0; i < localStorage.length; i++) {
          const k = localStorage.key(i);
          if (k?.startsWith("qsox")) prefs[k] = localStorage.getItem(k) ?? "";
        }
      } catch {
        // No storage: the files alone.
      }
      await api.settingsExport(path, JSON.stringify(prefs));
      settingsMessage = { text: `Saved to ${path}`, bad: false };
    } catch (e) {
      settingsMessage = { text: errorText(e), bad: true };
    }
  }
  async function restoreSettingsFile() {
    settingsMessage = null;
    const path = await open({ title: "Restore QSOXchange settings", multiple: false, filters: [{ name: "QSOXchange settings", extensions: ["zip"] }] });
    if (typeof path !== "string") return;
    const sure = await ask("Replace your settings with the ones in this file? QSOXchange restarts to use them. The settings replaced are kept as settings-before-restore.json.", { title: "Restore settings", kind: "warning" });
    if (!sure) return;
    try {
      const prefs = JSON.parse(await api.settingsImport(path)) as Record<string, string>;
      try {
        for (const [k, v] of Object.entries(prefs)) if (k.startsWith("qsox")) localStorage.setItem(k, v);
      } catch {
        // No storage: the files are back all the same.
      }
      await relaunch();
    } catch (e) {
      settingsMessage = { text: errorText(e), bad: true };
    }
  }

  // POTA's, VKFF's and AUSParks' lists of parks: downloaded, and kept up to date weekly once they're here.
  let pota = $state<{ count: number; updated: string | null } | null>(null);
  let potaMessage = $state<{ text: string; bad: boolean } | null>(null);
  let potaBusy = $state(false);
  $effect(() => {
    if (section === "lists") api.potaListStatus().then((s) => (pota = s)).catch(() => {});
  });
  async function downloadParkLists() {
    potaMessage = null;
    potaBusy = true;
    try {
      pota = await api.potaListDownload();
      potaMessage = { text: `Downloaded: ${pota.count.toLocaleString()} parks`, bad: false };
      // AUSParks' came with them.
      aus = await api.ausparksStatus().catch(() => aus);
    } catch (e) {
      potaMessage = { text: errorText(e), bad: true };
    } finally {
      potaBusy = false;
    }
  }

  // The AUSParks list: built in, or a newer one loaded from its directory's CSV.
  let aus = $state<{ count: number; updated: string | null } | null>(null);
  let ausMessage = $state<{ text: string; bad: boolean } | null>(null);
  $effect(() => {
    if (section === "lists") api.ausparksStatus().then((s) => (aus = s)).catch(() => {});
  });
  async function loadAusParks() {
    ausMessage = null;
    const path = await open({ title: "AUSParks park list", multiple: false, filters: [{ name: "AUSParks CSV", extensions: ["csv"] }] });
    if (typeof path !== "string") return;
    try {
      aus = await api.ausparksLoad(path);
      ausMessage = { text: `Loaded: ${aus.count.toLocaleString()} parks`, bad: false };
    } catch (e) {
      ausMessage = { text: errorText(e), bad: true };
    }
  }

  async function chooseBackupFolder() {
    const dir = await open({ directory: true, multiple: false, title: "Folder for backups" });
    if (typeof dir === "string") backup.folder = dir;
  }

  // WSJT-X's status as it changes, while these settings are open.
  $effect(() => {
    const off = listen<WsjtxStatus>(WSJTX_STATUS_EVENT, (e) => (wsjtxStatus = e.payload));
    return () => {
      off.then((f) => f());
    };
  });

  onMount(async () => {
    api.wsjtxStatus().then((s) => (wsjtxStatus = s)).catch(() => {});
    try {
      scp = await api.scpStatus();
      cty = await api.ctyStatus();
      lists = await api.codeLists();
    } catch (e) {
      scpMessage = errorText(e);
      scpError = true;
    }
  });

  async function updateCty(action: () => Promise<CtyStatus | null>) {
    ctyBusy = true;
    ctyMessage = "";
    try {
      const s = await action();
      if (s) {
        cty = s;
        ctyMessage = `Loaded ${s.count} countries`;
        ctyError = false;
        onctychange?.();
      }
    } catch (e) {
      ctyMessage = errorText(e);
      ctyError = true;
    } finally {
      ctyBusy = false;
    }
  }

  const downloadCty = () => updateCty(api.ctyDownload);

  const importCty = () =>
    updateCty(async () => {
      const path = await open({
        title: "Import cty.csv",
        filters: [{ name: "Country file", extensions: ["csv"] }],
        multiple: false,
        directory: false,
      });
      return path ? api.ctyImport(path) : null;
    });

  async function updateList(file: string, action: () => Promise<CodeListStatus[] | null>) {
    listBusy = file;
    delete listMessage[file];
    try {
      const s = await action();
      if (s) {
        lists = s;
        const l = s.find((x) => x.file === file);
        listMessage[file] = { text: `Loaded ${l?.count ?? 0} ${l?.item ?? "code"}s`, bad: false };
        oncodeschange?.();
      }
    } catch (e) {
      listMessage[file] = { text: errorText(e), bad: true };
    } finally {
      listBusy = "";
    }
  }

  const downloadList = (file: string) => updateList(file, () => api.codeListDownload(file));

  const importList = (file: string) =>
    updateList(file, async () => {
      const ext = file.includes(".") ? file.split(".").pop()! : "";
      const path = await open({
        title: `Import ${file}`,
        filters: ext ? [{ name: file, extensions: [ext] }] : [],
        multiple: false,
        directory: false,
      });
      return path ? api.codeListImport(file, path) : null;
    });

  async function updateScp(action: () => Promise<ScpStatus | null>) {
    scpBusy = true;
    scpMessage = "";
    try {
      const s = await action();
      if (s) {
        scp = s;
        scpMessage = `Loaded ${s.count.toLocaleString()} calls`;
        scpError = false;
      }
    } catch (e) {
      scpMessage = errorText(e);
      scpError = true;
    } finally {
      scpBusy = false;
    }
  }

  const download = () => updateScp(api.scpDownload);

  const importFile = () =>
    updateScp(async () => {
      const path = await open({
        title: "Import MASTER.SCP",
        filters: [{ name: "Super Check Partial", extensions: ["scp", "SCP", "txt"] }],
        multiple: false,
        directory: false,
      });
      return path ? api.scpImport(path) : null;
    });

  async function test() {
    testBusy = true;
    testMessage = "";
    try {
      testMessage = await api.qrzTest($state.snapshot(qrz) as QrzConfig);
      testError = false;
    } catch (e) {
      testMessage = errorText(e);
      testError = true;
    } finally {
      testBusy = false;
    }
  }

  function confirmedText(s: MergeSummary): string {
    const marked =
      (s.on_clublog ? ` ${s.on_clublog.toLocaleString()} contacts marked as on Club Log (C).` : "") +
      (s.on_qrz ? ` ${s.on_qrz.toLocaleString()} contacts marked as in the QRZ Logbook (Q).` : "") +
      (s.skipped ? ` Club Log couldn't send ${s.skipped === 1 ? "one contact" : `${s.skipped} contacts`} (a fault on its side), so ${s.skipped === 1 ? "it was" : "they were"} left out.` : "") +
      (s.note ? ` ${s.note}` : "");
    const since = s.since ? ` since ${s.since}` : "";
    if (!s.confirmed) return `No ${s.since ? "new " : ""}confirmed contacts found${since}.${marked}`;
    const parts = s.updated || !s.eqsl ? [`${s.updated.toLocaleString()} contacts newly confirmed`] : [];
    if (s.eqsl) parts.push(`${s.eqsl.toLocaleString()} newly confirmed by eQSL${s.eqsl_ag ? ` (${s.eqsl_ag.toLocaleString()} AG)` : ""}`);
    if (s.already) parts.push(`${s.already.toLocaleString()} already confirmed`);
    if (s.unmatched) parts.push(`${s.unmatched.toLocaleString()} not in this log (no contact with the same call and band within 30 minutes)`);
    return `${s.confirmed.toLocaleString()} confirmations${since}: ${parts.join(", ")}.${marked}`;
  }

  async function sync(which: string, action: () => Promise<string>) {
    syncBusy = which;
    syncMessage[which] = { text: "", bad: false };
    try {
      syncMessage[which] = { text: await action(), bad: false };
    } catch (e) {
      syncMessage[which] = { text: errorText(e), bad: true };
    } finally {
      syncBusy = "";
    }
  }

  /** Show or hide a band's spots (a band's id, or "microwave"). */
  function setBand(id: string, on: boolean) {
    const rest = cluster.hide_bands.filter((b) => b !== id);
    cluster.hide_bands = on ? rest : [...rest, id];
  }
  function setMode(id: string, on: boolean) {
    const rest = cluster.hide_modes.filter((m) => m !== id);
    cluster.hide_modes = on ? rest : [...rest, id];
  }

  /** The Club Log settings, with the station's callsign when none is given. */
  const clublogConfig = (): ClubLogConfig => ({
    ...($state.snapshot(clublog) as ClubLogConfig),
    callsign: clublog.callsign.trim() || stationCall,
  });

  /** Re-send everything to Club Log: clicked once it asks "Sure?", a second click within 4 s sends. */
  let resendArmed = $state(false);
  let resendTimer: ReturnType<typeof setTimeout> | undefined;
  function uploadToClubLog(all: boolean) {
    if (all && !resendArmed) {
      resendArmed = true;
      clearTimeout(resendTimer);
      resendTimer = setTimeout(() => (resendArmed = false), 4000);
      return;
    }
    resendArmed = false;
    sync("clublog-up", async () => {
      const r = await api.clublogUpload(clublogConfig(), all);
      onlogchange(r.view);
      return r.message;
    });
  }

  const fetchConfirmations = (which: string, fetch: () => Promise<{ summary: MergeSummary; view: LogView }>) =>
    sync(which, async () => {
      const r = await fetch();
      onlogchange(r.view);
      return confirmedText(r.summary);
    });

  function link(e: MouseEvent, url: string) {
    e.preventDefault();
    openUrl(url);
  }

  /** Notifications on a phone: asked for here, when you choose. */
  let notifyAllowed = $state(false);
  onMount(() => {
    if (isMobile) isPermissionGranted().then((g) => (notifyAllowed = g)).catch(() => {});
  });
  async function allowNotifications() {
    try {
      notifyAllowed = (await isPermissionGranted()) || (await requestPermission()) === "granted";
    } catch {
      notifyAllowed = false;
    }
  }

  /** HamQTH's Test login. */
  let hamqthBusy = $state(false);
  let hamqthMessage = $state("");
  let hamqthError = $state(false);
  async function testHamqth() {
    hamqthBusy = true;
    hamqthMessage = "";
    try {
      hamqthMessage = await api.hamqthTest($state.snapshot(qrz) as QrzConfig);
      hamqthError = false;
    } catch (e) {
      hamqthMessage = errorText(e);
      hamqthError = true;
    } finally {
      hamqthBusy = false;
    }
  }
</script>

  <div class="form">
    {#if section === "scp"}
    <h3>Super Check Partial</h3>
    <p class="hint">
      As you type a callsign, matching calls from MASTER.SCP and your log are shown under the entry line, with calls
      one character different (N+1) after them. Type <code>?</code> for any one character.
    </p>
    <p class="status">
      {#if scp == null}
        …
      {:else if scp.count}
        <span class="ok">{scp.count.toLocaleString()} calls</span>
        {#if scp.updated}— updated {dateTimeText(scp.updated)} {zoneLabel()}{/if}
      {:else}
        No MASTER.SCP yet: only calls in your log will be suggested.
      {/if}
    </p>
    <div class="row">
      <button onclick={download} disabled={scpBusy}>{scpBusy ? "Working…" : "Download latest"}</button>
      <button onclick={importFile} disabled={scpBusy}>Import file…</button>
    </div>
    {#if scpMessage}<p class="status" class:bad={scpError}>{scpMessage}</p>{/if}
    <p class="hint">
      Downloads from
      <a href="https://www.supercheckpartial.com" onclick={(e) => link(e, "https://www.supercheckpartial.com")}
        >supercheckpartial.com</a
      >. Update it before each contest.
    </p>
    {/if}
    {#if section === "country"}
    <h3>Country file</h3>
    <p class="hint">
      In general logs, shows each station's DXCC country, continent and zones, and whether it's a new one for you.
    </p>
    <p class="status">
      {#if cty == null}
        …
      {:else if cty.count}
        <span class="ok">{cty.count} countries</span>
        {#if cty.updated}— updated {dateTimeText(cty.updated)} {zoneLabel()}{/if}
      {:else}
        No country file yet: countries won't be shown.
      {/if}
    </p>
    <div class="row">
      <button onclick={downloadCty} disabled={ctyBusy}>{ctyBusy ? "Working…" : "Download latest"}</button>
      <button onclick={importCty} disabled={ctyBusy}>Import file…</button>
    </div>
    {#if ctyMessage}<p class="status" class:bad={ctyError}>{ctyMessage}</p>{/if}
    <p class="hint">
      Downloads cty.csv from
      <a href="https://www.country-files.com" onclick={(e) => link(e, "https://www.country-files.com")}
        >country-files.com</a
      >, updated every few weeks as DXpeditions come and go.
    </p>
    {/if}
    {#if section === "lists"}
    <h3>POTA, VKFF and AUSParks park lists</h3>
    <p class="status">
      {#if pota}
        {#if pota.count}
          <span class="ok">{pota.count.toLocaleString()} parks</span>
          {#if pota.updated}— downloaded {dateTimeText(pota.updated)} {zoneLabel()}{/if}
        {:else}
          Not downloaded yet
        {/if}
      {:else}…{/if}
    </p>
    <div class="row">
      <button onclick={downloadParkLists} disabled={potaBusy}>{potaBusy ? "Downloading…" : "Download now"}</button>
    </div>
    {#if potaMessage}<p class="status" class:bad={potaMessage.bad} class:ok={!potaMessage.bad}>{potaMessage.text}</p>{/if}
    <p class="hint">
      Every POTA park in the world (from pota.app, about 10 MB), every VKFF one (from ParksnPeaks) and every active
      AUSParks one (from ausparks.com), so a park typed in the field is named and checked with no internet. Once they're here, they're downloaded again each week when
      QSOXchange starts with a connection. Download them before you head out on a computer that goes to the field.
    </p>
    <h3>AUSParks park list</h3>
    <p class="status">
      {#if aus}
        <span class="ok">{aus.count.toLocaleString()} parks</span>
        {aus.updated ? `— loaded ${dateTimeText(aus.updated)} ${zoneLabel()}` : "— the list built into this version"}
      {:else}…{/if}
    </p>
    <div class="row"><button onclick={loadAusParks}>Load a newer list…</button></div>
    {#if ausMessage}<p class="status" class:bad={ausMessage.bad} class:ok={!ausMessage.bad}>{ausMessage.text}</p>{/if}
    <p class="hint">
      Names and places for AUSParks references (AUS-0133), for park logs and park-to-park contacts, offline. Download
      now above brings the latest with the other park lists. Or open
      <a href="https://ausparks.com/parks.php" onclick={(e) => link(e, "https://ausparks.com/parks.php")}>ausparks.com/parks.php</a>,
      click Download CSV with no filters, and load the file here.
    </p>
    {#if !lists.length}<p class="hint">No contest uses a downloadable code list.</p>{/if}
    {#each lists as l (l.file)}
      <h3>{l.contests.join(", ")} list</h3>
      <p class="hint">
        Checks the {l.item} codes received and sent in {l.contests.join(" and ")}, shows which {l.item} each code
        is, and lists matching {l.item}s as you type a code or place.
      </p>
      <p class="status">
        {#if l.count}
          <span class="ok">{l.count} {l.item}s</span>
          {#if l.updated}— updated {dateTimeText(l.updated)} {zoneLabel()}{/if}
        {:else if l.error}
          <span class="bad">{l.error}</span>
        {/if}
      </p>
      <div class="row">
        {#if l.url}
          <button onclick={() => downloadList(l.file)} disabled={!!listBusy}>
            {listBusy === l.file ? "Working…" : "Download latest"}
          </button>
        {/if}
        <button onclick={() => importList(l.file)} disabled={!!listBusy}>Import file…</button>
      </div>
      {#if listMessage[l.file]}
        <p class="status" class:bad={listMessage[l.file].bad}>{listMessage[l.file].text}</p>
      {/if}
      <p class="hint">
        {#if l.url}
          Downloads {l.file} from
          <a href={l.url} onclick={(e) => link(e, l.url)}>{new URL(l.url).hostname}</a>. Download it again when a new
          list is published, or import one you've been sent.
        {:else}
          Import {l.file} when a new list is published.
        {/if}
      </p>
    {/each}
    {/if}
    {#if section === "qrz"}
    <h3>QRZ.com</h3>
    <label class="check" title="Show each station's name, QTH and grid from QRZ.com as you type the call">
      <input type="checkbox" bind:checked={qrz.enabled} />
      Look up each callsign on QRZ.com
    </label>
    <div class="row">
      <label title="Your QRZ.com login: usually your callsign">Username <input bind:value={qrz.username} autocomplete="off" spellcheck="false" /></label>
      <label title="Your QRZ.com password, kept in QSOXchange's settings on this computer">Password <input type="password" bind:value={qrz.password} autocomplete="off" /></label>
    </div>
    <div class="row">
      <button onclick={test} disabled={testBusy || !qrz.username || !qrz.password} title="Sign in to QRZ.com with these, and say what your subscription gives">
        {testBusy ? "Checking…" : "Test login"}
      </button>
    </div>
    {#if testMessage}<p class="status" class:bad={testError} class:ok={!testError}>{testMessage}</p>{/if}
    <p class="hint">
      Name, location and grid need a QRZ.com XML Logbook Data subscription; free accounts get name and country.
      Your password is stored in QSOXchange's settings file on this computer.
    </p>
    <h3>HamQTH</h3>
    <label class="check" title="Look each callsign up on HamQTH too: free with an account, with the grid and address">
      <input type="checkbox" checked={!!qrz.hamqth} onchange={(e) => (qrz.hamqth = e.currentTarget.checked)} />
      Look up each callsign on HamQTH (free)
    </label>
    <div class="row">
      <label title="Your HamQTH login: usually your callsign">
        User name <input value={qrz.hamqth_username ?? ""} oninput={(e) => (qrz.hamqth_username = e.currentTarget.value)} autocomplete="off" spellcheck="false" />
      </label>
      <label title="Your HamQTH password, kept in QSOXchange's settings on this computer">
        Password <input type="password" value={qrz.hamqth_password ?? ""} oninput={(e) => (qrz.hamqth_password = e.currentTarget.value)} autocomplete="off" />
      </label>
    </div>
    <div class="row">
      <button onclick={testHamqth} disabled={hamqthBusy || !qrz.hamqth_username || !qrz.hamqth_password} title="Sign in to HamQTH with these">
        {hamqthBusy ? "Checking…" : "Test login"}
      </button>
    </div>
    {#if hamqthMessage}<p class="status" class:bad={hamqthError} class:ok={!hamqthError}>{hamqthMessage}</p>{/if}
    <p class="hint">
      A free account at hamqth.com gives each station's name, QTH and grid. With QRZ.com on too, QRZ.com is asked first, and
      HamQTH fills in what it didn't find: a call it hasn't, or the grid and address a QRZ.com account without the XML
      subscription doesn't give.
    </p>
    <h3>QRZ Logbook</h3>
    <div class="row">
      <label title="From the QRZ Logbook page, under Settings: lets QSOXchange send contacts to your logbook and read its confirmations">
        QRZ Logbook API key
        <input class="mono" type="password" bind:value={qrz.logbook_key} autocomplete="off" spellcheck="false" placeholder="XXXX-XXXX-XXXX-XXXX" />
      </label>
    </div>
    <label class="check" title={qrz.logbook_key.trim() ? "Upload each contact to your QRZ Logbook the moment it's logged" : "Add the QRZ Logbook API key first"}>
      <input type="checkbox" bind:checked={qrz.realtime} disabled={!qrz.logbook_key.trim()} />
      Send each contact to the QRZ Logbook as it's logged
    </label>
    <div class="row">
      <button
        onclick={() => fetchConfirmations("qrz", () => api.qrzSync(qrz.logbook_key))}
        disabled={!!syncBusy || !logOpen || !qrz.logbook_key.trim()}
        title={logOpen
          ? "Mark every contact in your QRZ Logbook as in it (Q), and the ones it confirms as confirmed"
          : "Open a log first"}
      >
        {syncBusy === "qrz" ? "Fetching…" : "Fetch from QRZ"}
      </button>
      <button
        onclick={() =>
          sync("qrz-up", async () => {
            const r = await api.qrzUpload(qrz.logbook_key);
            onlogchange(r.view);
            return r.message;
          })}
        disabled={!!syncBusy || !logOpen || !qrz.logbook_key.trim()}
        title={logOpen ? "Send the contacts in this log not yet in your QRZ Logbook (without a Q), 500 at a time" : "Open a log first"}
      >
        {syncBusy === "qrz-up" ? "Uploading…" : "Upload new contacts"}
      </button>
    </div>
    {#each ["qrz", "qrz-up"] as k (k)}
      {#if syncMessage[k]?.text}<p class="status" class:bad={syncMessage[k].bad} class:ok={!syncMessage[k].bad}>{syncMessage[k].text}</p>{/if}
    {/each}
    <p class="hint">
      The key is on the <a href="https://logbook.qrz.com/logbook" onclick={(e) => link(e, "https://logbook.qrz.com/logbook")}>QRZ Logbook</a>
      page under Settings. Fetch from QRZ marks every contact in your QRZ Logbook with a Q in the log, and the ones
      confirmed on QRZ, by LoTW or by card as confirmed; contacts are matched by callsign, band and time (within 30
      minutes), and nothing is added to the log. Upload new contacts sends the ones without a Q, 500 at a time (the
      QRZ Logbook takes them one by one), and marks them; ones it already has are marked too. Fetch first if your
      logbook was filled from another program.
    </p>
    {/if}
    {#if section === "clublog"}
    <h3>Club Log</h3>
    <label title="A token you make on clublog.org under Settings › API; it starts with cl_">
      API token
      <input
        class="mono"
        type="password"
        bind:value={clublog.token}
        placeholder="cl_…"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <div class="row">
      <label title="Which of your Club Log callsigns this log goes to; blank uses the station callsign">
        Callsign of your log on Club Log
        <input
          class="mono"
          bind:value={clublog.callsign}
          oninput={() => (clublog.callsign = clublog.callsign.toUpperCase())}
          placeholder={stationCall}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      <button
        onclick={() => sync("clublog-test", async () => api.clublogTest(clublogConfig()))}
        disabled={!!syncBusy || !clublog.token.trim()}
        title="Check the token with Club Log, and that the callsign is on its account"
      >
        {syncBusy === "clublog-test" ? "Checking…" : "Test token"}
      </button>
    </div>
    <label class="check" title="Upload each contact to Club Log the moment it's logged">
      <input type="checkbox" bind:checked={clublog.realtime} />
      Send each contact to Club Log as it's logged
    </label>
    <div class="row">
      <button
        onclick={() => fetchConfirmations("clublog", () => api.clublogSync(clublogConfig()))}
        disabled={!!syncBusy || !logOpen}
        title={logOpen
          ? "Mark every contact Club Log has as on Club Log (C), and those LoTW has confirmed there as confirmed"
          : "Open a log first"}
      >
        {syncBusy === "clublog" ? "Fetching…" : "Fetch from Club Log"}
      </button>
      <button
        onclick={() => uploadToClubLog(false)}
        disabled={!!syncBusy || !logOpen}
        title={logOpen ? "Send the contacts in this log not yet on Club Log (without a C)" : "Open a log first"}
      >
        {syncBusy === "clublog-up" ? "Uploading…" : "Upload new contacts"}
      </button>
      <button
        class:arm={resendArmed}
        onclick={() => uploadToClubLog(true)}
        disabled={!!syncBusy || !logOpen}
        title="Send every contact again, even ones Club Log has. It can make copies there if the times differ by seconds"
      >
        {resendArmed ? "Sure? It can make copies" : "Re-send all"}
      </button>
    </div>
    {#each ["clublog-test", "clublog-up", "clublog"] as k (k)}
      {#if syncMessage[k]?.text}<p class="status" class:bad={syncMessage[k].bad} class:ok={!syncMessage[k].bad}>{syncMessage[k].text}</p>{/if}
    {/each}
    <p class="hint">
      Each person makes their own token: on
      <a href="https://clublog.org/" onclick={(e) => link(e, "https://clublog.org/")}>clublog.org</a>, open Settings, then the
      API tab, give it a label such as QSOXchange and click Create token. Club Log shows the token once, so copy it
      straight into the box above. It starts with <b>cl_</b>. No password is needed, and the token only reaches the
      callsigns on your account. Fetch from Club Log marks every contact Club Log holds with a C in the log, and the ones
      it has matched with LoTW as confirmed; a big log takes a few dozen of the 500 requests Club Log allows a day. Upload
      new contacts sends only the ones without a C, so fetch first if your log was sent from another program. Re-send all
      sends everything: Club Log skips a contact only when its time matches to the second, so it can make copies. Tokens
      aren't kept in your log files.
    </p>
    {/if}
    {#if section === "lotw"}
    <h3>Logbook of The World</h3>
    <h4>Upload (push)</h4>
    <div class="row">
      <label class="grow" title="The Station Location you made in TQSL for this callsign, named exactly as it is there">
        TQSL Station Location
        <input bind:value={lotw.station_location} placeholder="As named in TQSL, e.g. Home" autocomplete="off" spellcheck="false" />
      </label>
    </div>
    <div class="row">
      <label class="grow" title="Where ARRL's TQSL program is; leave blank to find it where it's normally installed">
        TQSL program
        <input bind:value={lotw.tqsl_path} placeholder={tqslFound ?? "Found by itself where it's installed"} autocomplete="off" spellcheck="false" />
      </label>
      <button onclick={chooseTqsl} title="Pick the TQSL program yourself">Choose…</button>
    </div>
    <p class="status" class:ok={!!tqslFound} class:bad={tqslFound === null}>
      {tqslFound ? `TQSL: ${tqslFound}` : tqslFound === null ? "TQSL isn't installed here (or isn't where it says above)" : ""}
    </p>
    <label class="check" title={lotw.station_location.trim() ? "Sign each contact with TQSL and upload it to LoTW the moment it's logged" : "Type the TQSL Station Location first"}>
      <input type="checkbox" bind:checked={lotw.realtime} disabled={!lotw.station_location.trim()} />
      Sign and upload each contact to LoTW as it's logged (TQSL runs in the background; its certificate mustn't need a password)
    </label>
    <div class="row">
      <button
        onclick={() =>
          sync("lotw-up", async () => {
            const r = await api.lotwUpload($state.snapshot(lotw) as LotwConfig);
            onlogchange(r.view);
            return r.message;
          })}
        disabled={!!syncBusy || !logOpen || !tqslFound || !lotw.station_location.trim()}
        title={logOpen ? "Sign the contacts not yet sent with TQSL and upload them" : "Open a log first"}
      >
        {syncBusy === "lotw-up" ? "Signing and uploading…" : "Upload new contacts"}
      </button>
    </div>
    {#if syncMessage["lotw-up"]?.text}<p class="status" class:bad={syncMessage["lotw-up"].bad} class:ok={!syncMessage["lotw-up"].bad}>{syncMessage["lotw-up"].text}</p>{/if}

    <h4>Confirmations (pull)</h4>
    <div class="row">
      <label title="The callsign you sign in to the LoTW website with; blank uses the station callsign">
        LoTW callsign
        <input
          class="mono"
          bind:value={lotw.callsign}
          oninput={() => (lotw.callsign = lotw.callsign.toUpperCase())}
          placeholder={stationCall}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      <label title="Your LoTW website password (not the certificate's), kept in QSOXchange's settings on this computer">
        LoTW password
        <input type="password" bind:value={lotw.password} autocomplete="off" />
      </label>
      <button
        onclick={() => fetchConfirmations("lotw", () => api.lotwSync($state.snapshot(lotw) as LotwConfig))}
        disabled={!!syncBusy || !logOpen || !lotw.password}
        title={logOpen ? "Mark the contacts LoTW has confirmed since the last fetch as confirmed" : "Open a log first"}
      >
        {syncBusy === "lotw" ? "Fetching…" : "Fetch confirmations"}
      </button>
      <button
        onclick={() => fetchConfirmations("lotw", () => api.lotwSync($state.snapshot(lotw) as LotwConfig, true))}
        disabled={!!syncBusy || !logOpen || !lotw.password}
        title={logOpen ? "Fetch every confirmation LoTW has, not just the new ones" : "Open a log first"}
      >
        Fetch all
      </button>
    </div>
    {#if syncMessage.lotw?.text}<p class="status" class:bad={syncMessage.lotw.bad} class:ok={!syncMessage.lotw.bad}>{syncMessage.lotw.text}</p>{/if}
    <p class="hint">
      Uploads go through ARRL's TQSL, which signs them with your certificate: install it from
      <a href="https://lotw.arrl.org" onclick={(e) => link(e, "https://lotw.arrl.org")}>lotw.arrl.org</a>, load your
      certificate, and make a Station Location for this callsign; type its name above. Upload new contacts sends the
      open log's contacts not yet sent, skipping any LoTW already has, and marks them sent. Fetch confirmations logs in
      to the LoTW website with the callsign and password above and marks the contacts LoTW has matched as confirmed;
      nothing is added to the log. After the first time it asks only for confirmations since the last fetch for this log,
      which is much quicker; Fetch all asks for every one again (importing contacts into the log does that next time too). The password is kept in QSOXchange's settings on this computer, not in your logs.
    </p>
    {/if}
    {#if section === "eqsl"}
    <h3>eQSL</h3>
    <div class="row">
      <label title="The username you sign in to eqsl.cc with: usually your callsign">
        eQSL username
        <input
          class="mono"
          bind:value={eqsl.username}
          oninput={() => (eqsl.username = eqsl.username.toUpperCase())}
          placeholder={stationCall}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      <label title="Your eqsl.cc password, kept in QSOXchange's settings on this computer">
        eQSL password
        <input type="password" bind:value={eqsl.password} autocomplete="off" />
      </label>
      <label title="Only if your eQSL account has more than one QTH (location): the nickname you gave this one on eQSL">
        QTH nickname
        <input bind:value={eqsl.qth_nickname} placeholder="If you have several" autocomplete="off" spellcheck="false" />
      </label>
      <button
        onclick={() => sync("eqsl-test", () => api.eqslTest($state.snapshot(eqsl) as EqslConfig))}
        disabled={!!syncBusy || !eqsl.username.trim() || !eqsl.password}
        title="Sign in to eQSL with these, to check them"
      >
        {syncBusy === "eqsl-test" ? "Checking…" : "Test login"}
      </button>
    </div>
    {#if syncMessage["eqsl-test"]?.text}<p class="status" class:bad={syncMessage["eqsl-test"].bad} class:ok={!syncMessage["eqsl-test"].bad}>{syncMessage["eqsl-test"].text}</p>{/if}
    <h4>Upload (push)</h4>
    <label class="check" title={eqsl.username.trim() && eqsl.password ? "Upload each contact to eQSL the moment it's logged" : "Add your eQSL username and password first"}>
      <input type="checkbox" bind:checked={eqsl.realtime} disabled={!eqsl.username.trim() || !eqsl.password} />
      Send each contact to eQSL as it's logged
    </label>
    <div class="row">
      <button
        onclick={() =>
          sync("eqsl-up", async () => {
            const r = await api.eqslUpload($state.snapshot(eqsl) as EqslConfig);
            onlogchange(r.view);
            return r.message;
          })}
        disabled={!!syncBusy || !logOpen || !eqsl.username.trim() || !eqsl.password}
        title={logOpen ? "Send the contacts not yet on eQSL (without an E) and mark them" : "Open a log first"}
      >
        {syncBusy === "eqsl-up" ? "Sending…" : "Upload new contacts"}
      </button>
    </div>
    {#if syncMessage["eqsl-up"]?.text}<p class="status" class:bad={syncMessage["eqsl-up"].bad} class:ok={!syncMessage["eqsl-up"].bad}>{syncMessage["eqsl-up"].text}</p>{/if}
    <h4>Confirmations (pull)</h4>
    <div class="row">
      <button
        onclick={() => fetchConfirmations("eqsl", () => api.eqslSync($state.snapshot(eqsl) as EqslConfig))}
        disabled={!!syncBusy || !logOpen || !eqsl.username.trim() || !eqsl.password}
        title={logOpen ? "Mark the contacts in your eQSL inbox since the last fetch as confirmed by eQSL" : "Open a log first"}
      >
        {syncBusy === "eqsl" ? "Fetching…" : "Fetch confirmations"}
      </button>
      <button
        onclick={() => fetchConfirmations("eqsl", () => api.eqslSync($state.snapshot(eqsl) as EqslConfig, true))}
        disabled={!!syncBusy || !logOpen || !eqsl.username.trim() || !eqsl.password}
        title={logOpen ? "Fetch your whole eQSL inbox, not just what's new" : "Open a log first"}
      >
        Fetch all
      </button>
    </div>
    {#if syncMessage.eqsl?.text}<p class="status" class:bad={syncMessage.eqsl.bad} class:ok={!syncMessage.eqsl.bad}>{syncMessage.eqsl.text}</p>{/if}
    <p class="hint">
      Your login at <a href="https://www.eqsl.cc" onclick={(e) => link(e, "https://www.eqsl.cc")}>eqsl.cc</a>. Upload new
      contacts sends the open log's contacts without an E, 250 at a time, and marks the ones eQSL took or already had;
      it says which it turned down, and why. Fetch confirmations reads your eQSL inbox (the eQSLs others have sent you)
      since the last fetch for this log, and marks the matching contacts as confirmed by eQSL, with AG where the sender is
      Authenticity Guaranteed; nothing is added to the log. eQSL confirmations don't count for ARRL awards (DXCC, WAS,
      VUCC); tick eQSL in Awards for the ones that take them. The password is kept in QSOXchange's settings on this
      computer, not in your logs.
    </p>
    {/if}
    {#if section === "pnp"}
    <h3>ParksnPeaks</h3>
    <div class="row">
      <label title="The callsign you log in to ParksnPeaks with">
        User ID
        <input class="mono" bind:value={pnp.user_id} oninput={() => (pnp.user_id = pnp.user_id.toUpperCase())} placeholder={stationCall} autocomplete="off" spellcheck="false" />
      </label>
      <label title="The API key from your ParksnPeaks profile (not your password)">
        API key
        <input class="mono" type="password" bind:value={pnp.api_key} autocomplete="off" spellcheck="false" />
      </label>
    </div>
    <p class="hint">
      For spotting yourself on <a href="https://parksnpeaks.org" onclick={(e) => link(e, "https://parksnpeaks.org")}>ParksnPeaks</a>
      when activating a VKFF (WWFF) park: <b>Spot me</b> in a park log's activation panel. The API key is on your
      ParksnPeaks profile page; it isn't your password. POTA parks are spotted to POTA, which needs nothing set up here.
      The key is kept in QSOXchange's settings on this computer, not in your logs.
    </p>
    {/if}
    {#if section === "pota" && POTA_UPLOAD_ALLOWED}
    <h3>POTA</h3>
    <div class="row">
      <label title="The email (or callsign) you sign in to pota.app with">
        Username
        <input bind:value={potaLogin.username} autocomplete="off" spellcheck="false" />
      </label>
      <label title="Your pota.app password">
        Password
        <input type="password" bind:value={potaLogin.password} autocomplete="off" spellcheck="false" />
      </label>
    </div>
    <div class="row">
      <button onclick={potaTest} disabled={loginBusy !== "" || !potaLogin.username.trim() || !potaLogin.password}>{loginBusy === "test" ? "Signing in…" : "Test sign-in"}</button>
      <button onclick={potaJobs} disabled={loginBusy !== ""} title="The uploads POTA has, as saved settings sign in">{loginBusy === "jobs" ? "Looking…" : "Recent uploads"}</button>
    </div>
    {#if potaSaid}<p class="status" class:bad={potaBad} class:ok={!potaBad}>{potaSaid}</p>{/if}
    {#if potaList.length}
      <ul class="pota-jobs">
        {#each potaList.slice(0, 10) as j, i (i)}
          <li><span class="mono">{j.reference}</span> {j.park} · {j.submitted.slice(0, 10)} · <b>{j.status}</b>{j.total ? ` · ${j.inserted} of ${j.total} contacts` : ""}{j.callsign ? ` · ${j.callsign}` : ""}</li>
        {/each}
      </ul>
    {/if}
    <p class="hint">
      For <b>Upload to POTA</b> in a park log: each POTA park and UTC day's file is sent to
      <a href="https://pota.app" onclick={(e) => link(e, "https://pota.app")}>pota.app</a>, signed in as you, as its own
      upload page does. POTA checks them in a while; Recent uploads shows what became of them. Accounts that sign in
      with a code as well (two-step) aren't supported. WWFF and other references are uploaded at their own sites. The
      password is kept in QSOXchange's settings on this computer, not in your logs.
    </p>
    {/if}
    {#if section === "weather"}
    <h3>Storm watch</h3>
    <label class="check">
      <input type="checkbox" bind:checked={stormPrefs.on} onchange={saveStormPrefs} />
      Warn me when a storm or strong wind is coming at {isMobile ? "where I am (or the park I'm activating)" : "my QTH (the station's grid square)"}
    </label>
    <div class="row">
      <label class="check">
        <input type="checkbox" bind:checked={stormPrefs.storms} onchange={saveStormPrefs} disabled={!stormPrefs.on} />
        Thunderstorms
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={stormPrefs.gusts} onchange={saveStormPrefs} disabled={!stormPrefs.on} />
        Gusts of
      </label>
      <label class="port"><input type="number" bind:value={stormPrefs.gustKmh} onchange={saveStormPrefs} min="20" max="200" step="5" disabled={!stormPrefs.on || !stormPrefs.gusts} /> km/h or more</label>
    </div>
    {#if LIGHTNING_ALLOWED}
      <div class="row">
        <label class="check">
          <input type="checkbox" bind:checked={stormPrefs.lightning} onchange={saveStormPrefs} disabled={!stormPrefs.on} />
          Lightning detected within
        </label>
        <label class="port"><input type="number" bind:value={stormPrefs.lightningKm} onchange={saveStormPrefs} min="5" max="100" step="5" disabled={!stormPrefs.on || !stormPrefs.lightning} /> km</label>
      </div>
    {/if}
    <label>
      Warn this far ahead
      <select bind:value={stormPrefs.hours} onchange={saveStormPrefs} disabled={!stormPrefs.on}>
        <option value={1}>1 hour</option>
        <option value={2}>2 hours</option>
        <option value={3}>3 hours</option>
        <option value={6}>6 hours</option>
      </select>
    </label>
    {#if storm.error}
      <p class="status bad">{storm.error}</p>
    {:else if storm.checked}
      <p class="status" class:bad={storm.alerts.length > 0} class:ok={!storm.alerts.length}>
        {storm.alerts.length ? storm.alerts.map((a) => a.text).join(" · ") : `Nothing coming at ${storm.where} in the next ${stormPrefs.hours === 1 ? "hour" : `${stormPrefs.hours} hours`}`}
        (looked at {new Date(storm.checked).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })})
      </p>
    {/if}
    <p class="hint">
      Every 15 minutes while QSOXchange is open, it looks at the forecast for {isMobile ? "your position (the phone's location, or the park's)" : "your grid square"},
      in 15-minute steps, and warns before a thunderstorm (with hail, it says so) or a gust over your limit arrives: a
      notification, and a banner in the window. Each warning comes once, and again when it's half an hour away. It's
      Open-Meteo's forecast, not lightning detected near you, so take it as a heads-up, and disconnect the antenna when
      storms are near.{LIGHTNING_ALLOWED ? " Lightning detected near you is looked at every 3 minutes, from Blitzortung.org's volunteer network (its data under CC BY-SA 4.0): a warning when it's first within the distance, and again as it comes nearer." : ""} {isMobile ? "On a phone, allow notifications (Settings › DX cluster) for the warning to show with QSOXchange in the background." : ""}
      Kept on this {isMobile ? "phone" : "computer"}.
    </p>
    {#if !isMobile}
    <h3>Protect the station</h3>
    <p class="hint">
      When a thunderstorm is coming{LIGHTNING_ALLOWED ? " or lightning is near" : ""}, disconnect the radios from their
      antennas and switch their power off. <b>Ask me</b> puts a button on the storm warning; <b>by itself</b> does it
      when the storm is close (the minutes set below){LIGHTNING_ALLOWED ? ", or lightning is seen" : ""}. The antennas go
      first, then the power; back on, the other way round. Nothing is put back by itself: the buttons here and on the
      warning do that.
    </p>
    <div class="row">
      <label class="port" title="How close a thunderstorm must be before what's set to be done by itself is done">
        Close is within
        <input type="number" bind:value={protect.within_minutes} min="1" max="180" step="1" />
      </label>
      <span class="hint within">minutes of a thunderstorm{LIGHTNING_ALLOWED ? ", or lightning seen" : ""}: when <b>Do it by itself</b> acts</span>
    </div>
    <h4><ProtectIcon kind="antenna" size={13} /> Antenna switches</h4>
    <div class="row">
      <label>
        When a storm comes
        <select bind:value={protect.antennas_act}>
          {#each ACTS as [id, label] (id)}<option value={id}>{label}</option>{/each}
        </select>
      </label>
      <span class="hint within">Every switch below is disconnected, one after another.</span>
    </div>
    {#each protect.switches as sw, i (i)}
      <div class="switch">
        <div class="row">
          <label>
            Switch
            <select bind:value={sw.kind} onchange={() => delete switchSaid[i]}>
              <option value="genius">4O3A Antenna Genius</option>
              <option value="ultima">UltimaRF</option>
            </select>
          </label>
          <label title="What it's called in what QSOXchange says: blank for its kind">
            Name
            <input bind:value={sw.name} placeholder={sw.kind === "ultima" ? "UltimaRF" : "Antenna Genius"} autocomplete="off" />
          </label>
          <label title={sw.kind === "ultima" ? "The UltimaRF's address on your network (port 5005 unless another is given)" : "The Antenna Genius's address on your network (its API's port, 9007, unless another is given)"}>
            Address
            <input class="mono" bind:value={sw.address} placeholder="192.168.1.40" autocomplete="off" spellcheck="false" />
          </label>
          <button class="remove" onclick={() => removeSwitch(i)} title="Remove this switch">Remove</button>
        </div>
        {#if sw.kind === "ultima"}
          <div class="row">
            <label title="The UltimaRF can't leave all four ports disconnected: in a storm it switches to this one">
              Storm port
              <select bind:value={sw.storm_port}>
                <option value={0}>Choose one…</option>
                {#each [1, 2, 3, 4] as n (n)}<option value={n}>Port {n}</option>{/each}
              </select>
            </label>
          </div>
          <p class="hint">
            The UltimaRF can't leave all four antenna ports disconnected, so in a storm it switches to the storm port.
            Put a dummy load on it, or leave it empty and <b>don't transmit</b> while it's selected: an empty port is no
            load. Reconnect puts it back on the port it was on, with automatic selection if it had it. It takes one
            connection at a time, so close UltimaRF's Windows app if QSOXchange can't reach it.
          </p>
        {:else}
          <div class="row">
            <label class="check"><input type="checkbox" bind:checked={sw.port_a} /> Radio A</label>
            <label class="check"><input type="checkbox" bind:checked={sw.port_b} /> Radio B</label>
            <label title="Where the radios are switched: no antenna at all, or a spare antenna port with nothing on it">
              Switch them to
              <select bind:value={sw.antenna}>
                <option value={0}>No antenna (all disconnected)</option>
                {#each switchAntennas[i]?.length ? switchAntennas[i] : Array.from({ length: 8 }, (_, n) => ({ id: n + 1, name: "" })) as a (a.id)}
                  <option value={a.id}>Port {a.id}{a.name ? `: ${a.name}` : ""} (a spare, with nothing on it)</option>
                {/each}
              </select>
            </label>
          </div>
        {/if}
        <div class="row">
          <button onclick={() => switchRead(i)} disabled={protectBusy !== "" || !sw.address.trim()}
            >{protectBusy === `${i}-read` ? "Reading…" : sw.kind === "ultima" ? "Read status" : "Read antennas"}</button
          >
          <button onclick={() => switchOne(i, true)} disabled={protectBusy !== "" || !sw.address.trim()}>{protectBusy === `${i}-off` ? "Disconnecting…" : "Disconnect now"}</button>
          <button onclick={() => switchOne(i, false)} disabled={protectBusy !== "" || !sw.address.trim()}>{protectBusy === `${i}-on` ? "Reconnecting…" : "Reconnect"}</button>
        </div>
        {#if switchSaid[i]}<p class="status" class:bad={switchSaid[i].bad} class:ok={!switchSaid[i].bad}>{switchSaid[i].text}</p>{/if}
      </div>
    {/each}
    <div class="row"><button onclick={addSwitch}>Add an antenna switch</button></div>
    <h4><ProtectIcon kind="power" size={13} /> Power switches: TP-Link Tapo plugs (P100)</h4>
    <div class="row">
      <label>
        When a storm comes
        <select bind:value={protect.plug.act}>
          {#each ACTS as [id, label] (id)}<option value={id}>{label}</option>{/each}
        </select>
      </label>
      <span class="hint within">Every plug below is switched off, and on again, together.</span>
    </div>
    {#each plugRows as _, i (i)}
      <div class="row">
        <label title="The plug's address on your network">
          Plug {i + 1} address
          <input class="mono" bind:value={plugRows[i]} oninput={plugsChanged} placeholder="192.168.1.50" autocomplete="off" spellcheck="false" />
        </label>
        {#if plugRows.length > 1}
          <button class="remove" onclick={() => { plugRows.splice(i, 1); plugsChanged(); }} title="Remove this plug">Remove</button>
        {/if}
      </div>
    {/each}
    <div class="row"><button onclick={() => plugRows.push("")}>Add a plug</button></div>
    <div class="row">
      <label title="The email you sign in to the Tapo app with">
        Tapo email
        <input bind:value={protect.plug.username} autocomplete="off" spellcheck="false" />
      </label>
      <label title="Your Tapo app password">
        Tapo password
        <input type="password" bind:value={protect.plug.password} autocomplete="off" spellcheck="false" />
      </label>
    </div>
    <div class="row">
      <button onclick={plugRead} disabled={protectBusy !== "" || !protect.plug.addresses.trim()}>{protectBusy === "plug-read" ? "Looking…" : "Test"}</button>
      <button onclick={() => plugSwitch(false)} disabled={protectBusy !== "" || !protect.plug.addresses.trim()}>{protectBusy === "plug-off" ? "Switching off…" : "Power off now"}</button>
      <button onclick={() => plugSwitch(true)} disabled={protectBusy !== "" || !protect.plug.addresses.trim()}>{protectBusy === "plug-on" ? "Switching on…" : "Power on"}</button>
    </div>
    {#if plugSaid}<p class="status" class:bad={plugSaid.bad} class:ok={!plugSaid.bad}>{plugSaid.text}</p>{/if}
    <p class="hint">
      Both are reached on your own network, so QSOXchange must be running on a computer there. Give the antenna
      switch and each plug a fixed address in your router, so they're always where it looks. The antennas are never
      switched while a radio is transmitting: it waits up to 20 seconds for it to stop. An Antenna Genius's radios
      are taken off following the band (and off the FlexRadio, if they're on one), so a band change can't put an
      antenna back. Reconnect puts it all back as it was, even after QSOXchange has been closed. The plugs sign in with your Tapo account; if one
      turns the sign-in down, its message says what to change in the Tapo app. The password is kept in QSOXchange's
      settings on this computer, not in your logs.
    </p>
    {/if}
    {/if}
    {#if section === "confirm"}
    <h3>Fetching by itself</h3>
    <label class="check">
      <input type="checkbox" checked={autoFetch.on} onchange={(e) => setAutoFetch(e.currentTarget.checked)} />
      Fetch confirmations from LoTW, Club Log and QRZ when a log opens, and every six hours while it's open
    </label>
    <p class="hint">
      As the log's Fetch confirmations button does, from each one set up under Integrations. Opening a log fetches only if
      it hasn't been fetched into in the last half hour. A Club Log fetch of a big log uses a few dozen of the 500 requests
      Club Log allows a day; it stops when only 50 are left. Kept on this computer.
    </p>
    <h3>Confirmations from a file</h3>
    <div class="row">
      <button
        onclick={() =>
          fetchConfirmations("file", async () => {
            const path = await open({
              title: "Import confirmations",
              filters: [{ name: "ADIF", extensions: ["adi", "adif", "ADI", "txt"] }],
              multiple: false,
              directory: false,
            });
            if (!path) throw new Error("No file chosen");
            return api.importConfirmations(path);
          })}
        disabled={!!syncBusy || !logOpen}
        title={logOpen ? "Mark contacts an ADIF file confirms as confirmed" : "Open a log first"}
      >
        {syncBusy === "file" ? "Reading…" : "Import confirmations file…"}
      </button>
    </div>
    {#if syncMessage.file?.text}<p class="status" class:bad={syncMessage.file.bad} class:ok={!syncMessage.file.bad}>{syncMessage.file.text}</p>{/if}
    <p class="hint">
      An ADIF file from LoTW (lotwreport.adi, with "include QSL details"), Club Log or QRZ Logbook. Contacts it
      confirms are matched by callsign, band and time (within 30 minutes) and marked confirmed; nothing is added to the log.
    </p>
    {/if}
    {#if section === "cluster"}
    <h3>DX cluster</h3>
    <label class="check">
      <input type="checkbox" bind:checked={cluster.enabled} />
      Show spots of countries I still need, in general logs
    </label>
    <div class="row">
      <label class="host">
        Cluster
        <select value={addingCluster ? ADD_CLUSTER : clusterNode} onchange={(e) => chooseCluster(e.currentTarget.value)}>
          {#each KNOWN_CLUSTERS as k (k.node)}
            <option value={k.node}>{k.name}: {k.node}</option>
          {/each}
          {#if ownClusters.length}
            <optgroup label="Your clusters">
              {#each ownClusters as n (n)}<option value={n}>{n}</option>{/each}
            </optgroup>
          {/if}
          <option value={ADD_CLUSTER}>Add my own cluster…</option>
        </select>
      </label>
      {#if !addingCluster && ownClusters.includes(clusterNode)}
        <button class="remove" onclick={removeCluster} title="Take {clusterNode} off the list">Remove</button>
      {/if}
      <label>
        Login callsign
        <input
          class="mono"
          bind:value={cluster.callsign}
          oninput={() => (cluster.callsign = cluster.callsign.toUpperCase())}
          placeholder={stationCall}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
    </div>
    {#if addingCluster}
      <div class="row add-cluster">
        <label class="host">
          Address
          <input bind:value={newClusterHost} placeholder="dxc.example.org" autocomplete="off" spellcheck="false" />
        </label>
        <label class="port">Port <input type="number" bind:value={newClusterPort} min="1" max="65535" /></label>
        <button class="primary" onclick={addCluster}>Add</button>
        <button onclick={() => (addingCluster = false)}>Cancel</button>
      </div>
      {#if newClusterProblem}<p class="status bad">{newClusterProblem}</p>{/if}
      <p class="hint">Any DX Spider, AR-Cluster or CC Cluster node that takes telnet logins. Its address and port are on its web page or in cluster lists such as ng3k.com.</p>
    {/if}
    <p class="hint">
      Alert me to a station that's needed, when it's spotted here or decoded in WSJT-X (countries judged across every log
      in your database; awards by the log that's open). Alerts wait while you're transmitting, and while a call is on the
      entry line unless it's a new country or on your chase list; in a contest log only those two alert.
    </p>
    {#each [["country", "A new country"], ["band", "A country new on that band"], ["mode", "A country new in that mode (phone, CW or data)"], ["confirm", "Worked on that band but not confirmed there by LoTW or card"], ["lotw", "Confirmed on that band by card but not by LoTW"], ["award", "A new unit for an award (a CQ zone, WPX prefix, continent, DX Marathon country or zone, WIA award)"]] as [level, label] (level)}
      <label class="check">
        <input
          type="checkbox"
          checked={cluster.alert_needed.includes(level)}
          onchange={(e) => (cluster.alert_needed = e.currentTarget.checked ? [...cluster.alert_needed, level] : cluster.alert_needed.filter((l) => l !== level))}
        />
        {label}
      </label>
    {/each}
    <label class="check" title="For hunters who watch the cluster rather than POTA's spots. Many cluster operators frown on spotting yourself, and some nodes refuse it; it's never sent from a contest log">
      <input type="checkbox" checked={!!cluster.self_spot_parks} onchange={(e) => (cluster.self_spot_parks = e.currentTarget.checked)} />
      In a park activation, Spot me goes to the DX cluster too (with the park first: "POTA AU-1961"), as well as POTA and ParksnPeaks
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={cluster.alert_spotted} />
      Alert me when my own callsign is spotted: flashing in the DX cluster list, and in the Minimal view a SPOTTED alert in the corner (and a notification when QSOXchange isn't in front)
    </label>
    {#if isMobile}
      <!-- A phone asks for notifications here, when you choose, never in the middle of an alert. -->
      <div class="row">
        {#if notifyAllowed}
          <span class="hint">Notifications are allowed: an alert shows as one while QSOXchange is out of sight.</span>
        {:else}
          <button onclick={allowNotifications}>Allow notifications</button>
          <span class="hint">For alerts while QSOXchange is out of sight. Without them, alerts show only in QSOXchange.</span>
        {/if}
      </div>
    {/if}
    <div class="row">
      <button
        onclick={() => window.dispatchEvent(new CustomEvent("qsox-test-spotted-alert"))}
        title="Show the SPOTTED alert with a made-up spot of your call, and send its notification"
      >
        Test the alert
      </button>
    </div>

    <h4>Where you are heard</h4>
    <p class="hint">
      For the Heard layer of the world map, which shows the stations that hear your callsign. Each is its own connection
      to a free public service, and both use the callsign above.
    </p>
    <label class="check">
      <input type="checkbox" bind:checked={cluster.rbn} />
      Reverse Beacon Network: skimmers hearing your CW and RTTY (a live connection)
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={cluster.psk} />
      PSK Reporter: stations hearing your FT8, FT4 and other digital signals (asked for every five minutes)
    </label>

    <h4>Spots to show</h4>
    <p class="hint">
      Untick a band or a mode to hide its spots, for example the 2m spots from Europe that can't be worked from here. Your
      own callsign is always shown. A spot whose mode can't be told (nothing in its comment, and not on a calling
      frequency or in a band plan's segment) isn't hidden by the mode.
    </p>
    <div class="chips" role="group" aria-label="Bands to show">
      {#each FILTER_BANDS as b (b)}
        <label class="chip"><input type="checkbox" checked={!cluster.hide_bands.includes(b)} onchange={(e) => setBand(b, e.currentTarget.checked)} />{b}</label>
      {/each}
      <label class="chip"><input type="checkbox" checked={!cluster.hide_bands.includes(MICROWAVE_ID)} onchange={(e) => setBand(MICROWAVE_ID, e.currentTarget.checked)} />Microwave</label>
    </div>
    <div class="row">
      <button onclick={() => (cluster.hide_bands = [...FILTER_BANDS.filter((b) => !HF_BANDS.includes(b)), MICROWAVE_ID])}>HF bands only</button>
      <button onclick={() => (cluster.hide_bands = [])}>All bands</button>
    </div>
    <div class="chips" role="group" aria-label="Modes to show">
      {#each FILTER_MODES as m (m.id)}
        <label class="chip"><input type="checkbox" checked={!cluster.hide_modes.includes(m.id)} onchange={(e) => setMode(m.id, e.currentTarget.checked)} />{m.label}</label>
      {/each}
    </div>

    <p class="hint">
      A cluster allows one login per callsign, and this one (WA9PIE, running DXSpider) lets the newest login win: it
      drops the older connection. So if another program, such as N1MM+ or a second computer, is connected as
      {stationCall || "your callsign"}, the two knock each other off. Give each program its own number: for QSOXchange,
      add one to your callsign here, e.g. {stationCall ? `${stationCall}-1` : "VK2ABC-1"}. The default is the WA9PIE
      network (hrd.wa9pie.net, port 8000).
    </p>
    {/if}
    {#if section === "chat"}
    <h3>Chat</h3>
    <label class="check">
      <input type="checkbox" bind:checked={chat.enabled} />
      Chat with other QSOXchange stations
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={chat.notify} />
      Notify me of a message when QSOXchange isn't in front, the chat is out of sight, or it's in another room
    </label>
    <div class="row">
      <label class="check" title="A short, quiet two-note sound when someone else's message comes in and you're in another program">
        <input type="checkbox" bind:checked={chat.ping} />
        Play a soft ping for a message when QSOXchange isn't in front
      </label>
      <button onclick={ping} title="Play the ping">Test</button>
    </div>
    <label class="check" title="Each time QSOXchange starts, the chat opens in a window of its own; Pop back in puts it in the side panels">
      <input type="checkbox" bind:checked={chat.pop_out} />
      Open the chat in its own window when QSOXchange starts
    </label>
    <label>
      Server
      <input class="mono" bind:value={chat.server} placeholder="Blank for the QSOXchange chat server" autocomplete="off" spellcheck="false" />
    </label>
    <p class="hint">
      You chat as {stationCall || "the callsign in your log setup"}. The chat shows in the side panels and can be popped
      out into its own window; click a callsign in it to put it on the entry line.
    </p>
    <p class="hint">
      The first time you join a server, it registers your callsign to this computer, so no one else can chat as you,
      and the server's operator may need to approve it first: the chat says when it's waiting. To chat from another
      computer, ask the operator to remove your callsign, then join from the new one.
    </p>
    {/if}
    {#if section === "wsjtx"}
    <h3>WSJT-X</h3>
    <label class="check">
      <input type="checkbox" bind:checked={wsjtx.enabled} />
      Log contacts here as WSJT-X (or JTDX) logs them
    </label>
    <div class="row">
      <label class="host">
        UDP Server address
        <input class="mono" bind:value={wsjtx.address} placeholder="127.0.0.1" autocomplete="off" spellcheck="false" />
      </label>
      <label class="port">Port <input type="number" bind:value={wsjtx.port} min="1" max="65535" /></label>
    </div>
    {#if wsjtxStatus?.error}
      <p class="status bad">{wsjtxStatus.error}</p>
    {:else if wsjtxStatus?.listening}
      <p class="status ok">{wsjtxStatus.last_heard ? "Receiving data successfully" : "Listening, but nothing has been heard from WSJT-X yet"}</p>
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={wsjtx.adif_enabled} />
      Also hear its logged-contact ADIF broadcast (UDP or TCP)
    </label>
    {#if wsjtx.adif_enabled}
      <div class="row">
        <label class="port">Port <input type="number" bind:value={wsjtx.adif_port} min="1" max="65535" /></label>
      </div>
    {/if}
    {#if wsjtxStatus?.adif_error}
      <p class="status bad">{wsjtxStatus.adif_error}</p>
    {:else if wsjtxStatus?.adif_listening}
      <p class="status ok">Listening for the ADIF broadcast on port {wsjtx.adif_port}, by UDP and TCP</p>
    {/if}
    <p class="hint">
      The ADIF broadcast is WSJT-X's Secondary UDP Server (File › Settings › Reporting, the one N1MM and Log4OM use): tick
      "Enable logged contact ADIF broadcast", set the port to the same as here (2333 is usual), and tick "Use TCP/IP
      connection" if you like. Contacts come either way. Use it, or the UDP Server above, or both: one already in the
      log is skipped.
    </p>
    <p class="hint">
      In WSJT-X, open File › Settings › Reporting: set the UDP Server and port to the same as here, tick "Accept UDP
      requests", and tick "Prompt me to log QSO" or "Log automatically". When you log a contact there, it's logged in the
      open log here, with its time, band, mode, report and grid square. One already in the log is skipped.
    </p>
    <p class="hint">
      If JTAlert, GridTracker or another program is listening to WSJT-X too, set WSJT-X's UDP Server to a multicast address
      such as 224.0.0.1 and use the same here, so all of them hear it. Changes take effect when you save.
    </p>
    {/if}
    {#if section === "backup"}
    <h3>Backups</h3>
    <label class="check">
      <input type="checkbox" bind:checked={backup.enabled} />
      Back up my database when it's opened, every hour while it's open, and when QSOXchange closes (only when it has changed)
    </label>
    {#if !isMobile}
    <div class="row">
      <label class="grow">
        Folder
        <input bind:value={backup.folder} placeholder="A Backups folder beside the database" autocomplete="off" spellcheck="false" />
      </label>
      <button onclick={chooseBackupFolder}>Choose…</button>
      <label class="port">Keep <input type="number" bind:value={backup.keep} min="1" max="1000" /></label>
    </div>
    {/if}
    {#if backupStatus}
      <p class="status">
        {backupStatus.count
          ? `${backupStatus.count} backup${backupStatus.count === 1 ? "" : "s"} in ${backupStatus.folder}; the newest from ${backupStatus.latest_time ? dateTimeText(backupStatus.latest_time) : "?"} (${zoneLabel()})`
          : `No backups yet in ${backupStatus.folder}`}
      </p>
    {:else}
      <p class="status">Open your database to back it up.</p>
    {/if}
    <div class="row">
      <button onclick={backUpNow} disabled={backupBusy || !backupStatus}>{backupBusy ? "Backing up…" : "Back up now"}</button>
      {#if isMobile}
        <button onclick={shareBackup} disabled={backupBusy || !backupStatus} title="The newest backup to Drive, email or another phone">Send a backup…</button>
      {:else}
        <button onclick={() => backupStatus?.latest && revealItemInDir(backupStatus.latest)} disabled={!backupStatus?.latest}>Show backups</button>
      {/if}
    </div>
    {#if backupMessage}<p class="status" class:bad={backupMessage.bad} class:ok={!backupMessage.bad}>{backupMessage.text}</p>{/if}
    {#if isMobile}
    <p class="hint">
      On a phone, each backup is copied into <b>Downloads/QSOXchange/Backups</b> too (the newest 10), where Files sees it
      and clearing or reinstalling QSOXchange doesn't reach. A phone can be lost or broken in the field, so after an
      activation, <b>Send a backup…</b> to Drive (or email it to yourself) keeps one off the phone. To go back to one,
      Open database and choose it.
    </p>
    {/if}
    <p class="hint" class:hidden={isMobile}>
      Each backup is a whole copy of the database, named with the date and time it was made, and the oldest are removed
      past the number to keep. To go back to one, choose Open log, then open the backup as your database (or close
      QSOXchange and copy it over your database). A folder on another drive or a synced folder (OneDrive, Dropbox) keeps
      them safe if this computer's disk fails. Back up now uses the folder and number saved, so save first after changing them.
    </p>
    <h3>Your settings</h3>
    <div class="row">
      <button onclick={saveSettingsFile}>Save settings to a file…</button>
      <button onclick={restoreSettingsFile}>Restore settings from a file…</button>
    </div>
    {#if settingsMessage}<p class="status" class:bad={settingsMessage.bad} class:ok={!settingsMessage.bad}>{settingsMessage.text}</p>{/if}
    <p class="hint">
      One file with all of QSOXchange's settings: these settings, your station and keyer, your own contests and voice
      recordings, and how the window is laid out. Restore it after reinstalling, or on another computer. Your logs
      aren't in it: they're in your database and its backups above. It holds your passwords and keys, so keep it
      somewhere safe. Save these settings first if you've just changed them.
    </p>
    <h3>Backups in the cloud</h3>
    {#if cloud?.provider}
      <p class="status ok"><span class="cloudlogo">{@html CLOUD_LOGOS[cloud.provider] ?? ""}</span>Connected to {cloud.provider_name}{cloud.account ? `: ${cloud.account}` : ""}</p>
      <p class="status" class:bad={!!cloud.error}>
        {cloud.busy
          ? "Uploading…"
          : cloud.error
            ? cloud.error
            : cloud.last_upload
              ? `${cloud.count} backup${cloud.count === 1 ? "" : "s"} in ${cloud.provider_name}; checked ${cloud.last_time ? dateTimeText(cloud.last_time) : "?"} (${zoneLabel()}), the newest ${cloud.last_upload}`
              : "Nothing uploaded yet: the newest backup goes up after the next one, or Upload now."}
      </p>
      <label class="check">
        <input type="checkbox" bind:checked={backup.cloud_only} />
        Once a backup is in {cloud.provider_name}, keep only the newest on this computer
      </label>
      <div class="row">
        <button onclick={() => cloudDo(api.cloudSyncNow, "")} disabled={cloudBusy || cloud.busy || !backupStatus}>Upload now</button>
        <button onclick={() => cloudDo(api.cloudDisconnect, "Disconnected. The backups already there are left as they are.")} disabled={cloudBusy}>Disconnect</button>
      </div>
    {:else if cloud}
      <div class="row">
        {#each cloud.available as [id, name, ready] (id)}
          <button onclick={() => cloudDo(() => api.cloudConnect(id), "")} disabled={cloudBusy || !ready} title={ready ? `Sign in to ${name} in your browser` : `${name} isn't available in this version yet`}>
            <span class="cloudlogo">{@html CLOUD_LOGOS[id] ?? ""}</span>{cloudBusy ? "Waiting for the browser…" : `Connect ${name}…`}
          </button>
        {/each}
      </div>
    {/if}
    {#if cloudMessage}<p class="status" class:bad={cloudMessage.bad} class:ok={!cloudMessage.bad}>{cloudMessage.text}</p>{/if}
    <p class="hint">
      Each backup is also uploaded to QSOXchange's own folder in your account (under Apps, in Microsoft OneDrive or Dropbox), the
      same number kept there as here. QSOXchange can see only that folder, and your backups go nowhere but your own
      account. Disconnecting stops the uploads and leaves what's there.
    </p>
    <h3>ADIF backups as you log</h3>
    {#each backup.adif_folders as folder, i (folder)}
      {@const s = adifFolderState(folder)}
      <div class="row">
        <span class="grow">{folder}<br /><span class="status" class:bad={s.bad}>{s.text}</span></span>
        <button onclick={() => backup.adif_folders.splice(i, 1)}>Remove</button>
      </div>
    {/each}
    <div class="row">
      <button onclick={addAdifFolder}>Add a folder…</button>
    </div>
    <p class="hint">
      Each log in your database is kept as an ADIF (.adi) file in every folder here, rewritten within a few seconds of a
      contact being logged, edited or deleted. Use a second drive, a USB stick, a network share or a synced folder
      (OneDrive, Dropbox). A folder that's missing is tried again until it's back. These files follow your log, deletions
      included: the database backups above are what you go back to after a mistake.
    </p>
    {/if}
    {#if section === "connections"}
    <h3>Connections</h3>
    <p class="hint">
      When the DX cluster, the Reverse Beacon Network, PSK Reporter and the chat connected, dropped or were refused, and
      why, since QSOXchange started (newest first, times in UTC). Worth a look when something won't connect, and worth
      copying into an email when asking for help.
    </p>
    <div class="row">
      <button onclick={copyConnections} disabled={!connections.length}>{connectionsCopied ? "Copied" : "Copy"}</button>
    </div>
    {#if connections.length}
      <table class="netlog">
        <tbody>
          {#each connections as e, i (i)}
            <tr class:fail={!e.ok}>
              <td class="mono when">{whenText(e.time)}</td>
              <td class="svc">{SERVICE_NAMES[e.service] ?? e.service}</td>
              <td class="mark" aria-label={e.ok ? "ok" : "failed"}>{e.ok ? "✓" : "✗"}</td>
              <td>{e.text}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="status">Nothing yet: connections show here as they're made.</p>
    {/if}
    {/if}
  </div>


<style>
  .cloudlogo {
    display: inline-flex;
    width: 1.3em;
    height: 1.1em;
    margin-right: 0.45em;
    vertical-align: -0.2em;
  }
  .cloudlogo :global(svg) {
    width: 100%;
    height: 100%;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 6px;
  }
  .chip {
    flex-direction: row;
    align-items: center;
    gap: 4px;
    padding: 2px 8px 2px 6px;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 0.8rem;
    cursor: pointer;
  }
  h4 {
    margin: 8px 0 0;
    font-size: 0.8rem;
    color: var(--label);
  }
  h3 {
    margin: 6px 0 0;
    font-size: 0.95rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: end;
  }
  .row label {
    flex: 1;
    min-width: 0;
  }
  /* Boxes shrink to share the row, rather than push it past a narrow window's edge (a phone's). */
  .row label input,
  .row label select {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
  }
  .row label.host {
    flex: 2;
  }
  .row label.port {
    flex: 0 0 6em;
  }
  .row label.grow {
    flex: 1;
  }
  .switch {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .hint.within {
    flex: 1;
    align-self: center;
  }
  .hint.hidden {
    display: none;
  }
  .pota-jobs {
    margin: 6px 0;
    padding-left: 18px;
    font-size: 0.85rem;
  }
  .hint {
    font-size: 0.8rem;
    color: var(--muted);
    margin: 0;
  }
  button.arm {
    border-color: var(--bad);
    color: var(--bad);
  }
  .status {
    margin: 0;
    font-size: 0.85rem;
  }
  .ok {
    color: var(--ok);
  }
  .bad {
    color: var(--bad);
  }
  .row .remove {
    align-self: flex-end;
  }
  .add-cluster button {
    align-self: flex-end;
  }
  .netlog {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8rem;
    user-select: text;
    -webkit-user-select: text;
  }
  .netlog td {
    padding: 3px 6px;
    border-bottom: 1px solid var(--border);
    vertical-align: top;
  }
  .netlog .when {
    white-space: nowrap;
    color: var(--muted);
  }
  .netlog .svc {
    white-space: nowrap;
    font-weight: 600;
  }
  .netlog .mark {
    color: var(--ok);
    font-weight: 700;
  }
  .netlog tr.fail .mark {
    color: var(--bad);
  }
</style>
