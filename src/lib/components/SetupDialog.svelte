<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import Modal from "./Modal.svelte";
  import LogSetupForm from "./LogSetupForm.svelte";
  import PairingSettings from "./PairingSettings.svelte";
  import LookupSettings, {
    INTEGRATIONS,
    SECTIONS,
    isDevice,
    isIntegration,
    type DeviceTab,
    type Integration,
    type SettingsSection,
    type SettingsTab,
  } from "./LookupSettings.svelte";
  import { DEFAULT_CHAT_SERVER } from "$lib/api";
  import { isMobile } from "$lib/platform";

  /** Not on a phone or tablet: a rotator, an antenna switch and WSJT-X are a computer's, and so is LoTW (below), whose
   * uploads go through TQSL, which Android can't run: they go from the computer the activation's ADIF goes back to. */
  const NOT_MOBILE: SettingsTab[] = ["rotator", "antenna", "wsjtx"];
  import { protectOf } from "$lib/protect.svelte";
  import type { ProtectConfig } from "$lib/api";
  import type { BackupConfig, ChatConfig, ClubLogConfig, ClusterConfig, ContestDef, EqslConfig, LogSetup, LogView, LotwConfig, QrzConfig, Settings, WsjtxConfig } from "$lib/api";

  /** App-wide settings on the Lookups tab. */
  export type Lookups = {
    qrz: QrzConfig;
    cluster: ClusterConfig;
    clublog: ClubLogConfig;
    chat: ChatConfig;
    wsjtx: WsjtxConfig;
    backup: BackupConfig;
    lotw: LotwConfig;
    eqsl: EqslConfig;
    pnp: Settings["pnp"];
    pota: Settings["pota"];
    protect: ProtectConfig;
  };

  let {
    contests,
    log,
    settings,
    tab: firstTab = "log",
    onsave,
    onlogchange,
    onctychange,
    onclusterlogin,
    oncodeschange,
    device,
    onclose,
  }: {
    contests: ContestDef[];
    /** The log's setup, or a new log's; none when no log is open, for the Lookups tab alone. */
    log: { initial: LogSetup; isNew: boolean } | null;
    settings: Settings;
    tab?: "log" | SettingsSection;
    /** The log's checked setup (none without a log), and the lookup settings (none for a new log). */
    onsave: (setup: LogSetup | null, lookups: Lookups | null, name: string) => void;
    onlogchange: (view: LogView) => void;
    onctychange?: () => void;
    /** Pairing as a field logger gave it its own DX cluster name, already saved. */
    onclusterlogin?: (login: string) => void;
    oncodeschange?: () => void;
    /** The Radio, Rotator and Antenna tabs, each with its own Connect. */
    device?: Snippet<[DeviceTab]>;
    onclose: () => void;
  } = $props();

  // A new log is set up on its own; lookups are for the logs you have.
  const hasLog = untrack(() => !!log);
  const hasLookups = untrack(() => !log?.isNew);
  /** Which service the Integrations tab shows. */
  let integration = $state<Integration>(untrack(() => (isIntegration(firstTab) ? firstTab : "qrz")));
  let tab = $state<"log" | SettingsTab>(
    untrack(() =>
      !hasLookups ? "log" : (firstTab === "log" && !hasLog) || isIntegration(firstTab) ? "integrations" : firstTab,
    ),
  );
  /** The settings LookupSettings shows: the chosen service on the Integrations tab. */
  let section = $derived<SettingsSection>(tab === "integrations" || tab === "log" ? integration : tab);
  let tabs = $derived<["log" | SettingsTab, string][]>([
    ...(hasLog ? [["log", "Log setup"] as ["log", string]] : []),
    ...(hasLookups ? SECTIONS.filter(([id]) => !isMobile || !NOT_MOBILE.includes(id)) : []),
  ]);

  let form = $state<LogSetupForm>();
  /** A new log's name in the database; blank takes a suggested one. */
  let logName = $state("");

  /** A name worked out from the log: "US-0034 2026-12-15" for an activation, "CQWW CW 2026" for a contest. */
  function suggestedName(setup: LogSetup): string {
    const c = contests.find((c) => c.id === setup.contest_id);
    // A park or summit activation: the reference and the UTC day, e.g. "US-0034 2026-12-15".
    if (c && (c.number_rules === "pota" || c.number_rules === "sota") && setup.sent_number.trim())
      return `${setup.sent_number.trim()} ${setup.start.slice(0, 10)}`;
    if (c?.general) return c.name;
    const year = new Date(setup.start).getUTCFullYear();
    return `${c?.generic ? setup.generic.name || c.name : (c?.name ?? setup.contest_id)} ${year}`;
  }
  let qrz = $state(untrack(() => $state.snapshot(settings.qrz)) as QrzConfig);
  let cluster = $state(untrack(() => $state.snapshot(settings.cluster)) as ClusterConfig);
  let clublog = $state(untrack(() => $state.snapshot(settings.clublog)) as ClubLogConfig);
  let chat = $state(untrack(() => $state.snapshot(settings.chat)) as ChatConfig);
  let wsjtx = $state(untrack(() => $state.snapshot(settings.wsjtx)) as WsjtxConfig);
  let backup = $state(untrack(() => $state.snapshot(settings.backup)) as BackupConfig);
  let lotw = $state(untrack(() => $state.snapshot(settings.lotw)) as LotwConfig);
  let eqsl = $state(untrack(() => $state.snapshot(settings.eqsl)) as EqslConfig);
  let pnp = $state(untrack(() => $state.snapshot(settings.pnp ?? { user_id: "", api_key: "" })) as Settings["pnp"]);
  let pota = $state(untrack(() => $state.snapshot(settings.pota ?? { username: "", password: "" })) as Settings["pota"]);
  let protect = $state(untrack(() => protectOf($state.snapshot(settings.protect) as ProtectConfig | undefined)));

  function save() {
    let setup: LogSetup | null = null;
    if (hasLog) {
      setup = form?.save() ?? null;
      if (!setup) {
        // Show what needs fixing.
        tab = "log";
        return;
      }
    }
    const lookups = hasLookups
      ? {
          qrz: $state.snapshot(qrz) as QrzConfig,
          cluster: $state.snapshot(cluster) as ClusterConfig,
          clublog: { ...($state.snapshot(clublog) as ClubLogConfig), callsign: clublog.callsign.trim() || settings.station.callsign },
          chat: { ...($state.snapshot(chat) as ChatConfig), server: chat.server.trim() || DEFAULT_CHAT_SERVER },
          wsjtx: { ...($state.snapshot(wsjtx) as WsjtxConfig), address: wsjtx.address.trim() || "127.0.0.1", port: Number(wsjtx.port) || 2237, adif_port: Number(wsjtx.adif_port) || 2333 },
          backup: { ...($state.snapshot(backup) as BackupConfig), folder: backup.folder.trim(), keep: Math.max(1, Math.round(Number(backup.keep)) || 20) },
          lotw: {
            ...($state.snapshot(lotw) as LotwConfig),
            callsign: lotw.callsign.trim().toUpperCase(),
            station_location: lotw.station_location.trim(),
            tqsl_path: lotw.tqsl_path.trim(),
          },
          eqsl: { ...($state.snapshot(eqsl) as EqslConfig), username: eqsl.username.trim().toUpperCase(), qth_nickname: eqsl.qth_nickname.trim() },
          pnp: { user_id: pnp.user_id.trim().toUpperCase(), api_key: pnp.api_key.trim() },
          pota: { username: pota.username.trim(), password: pota.password },
          protect: ((p) => ({
            ...p,
            plug: { ...p.plug, addresses: p.plug.addresses.trim(), username: p.plug.username.trim() },
            // Switches with no address are left out.
            switches: p.switches
              .filter((s) => s.address.trim())
              .map((s) => ({
                ...s,
                name: s.name.trim(),
                address: s.address.trim(),
                antenna: Math.max(0, Math.round(Number(s.antenna)) || 0),
                storm_port: Math.min(4, Math.max(0, Math.round(Number(s.storm_port)) || 0)),
              })),
          }))(protectOf($state.snapshot(protect) as ProtectConfig)),
        }
      : null;
    onsave(setup, lookups, logName.trim() || (setup ? suggestedName(setup) : ""));
  }
  const INTEGRATION_TIPS: Record<Integration, string> = {
    qrz: "Callsign lookups, and the QRZ Logbook: upload contacts and fetch confirmations",
    clublog: "Upload contacts to Club Log and fetch its LoTW matches",
    lotw: "Sign and upload contacts with TQSL, and fetch LoTW confirmations",
    eqsl: "Upload contacts to eQSL and fetch the eQSLs in your inbox",
    pnp: "Spot yourself on ParksnPeaks when activating a VKFF (WWFF) park",
    pota: "Upload an activation's log to pota.app",
  };
</script>

<Modal title={log?.isNew ? "New log" : "Settings"} {onclose} wide>
  {#if tabs.length > 1}
    <div class="tabs" role="tablist">
      {#each tabs as [id, label] (id)}
        <button
          role="tab"
          aria-selected={tab === id}
          class:on={tab === id}
          onclick={(e) => {
            tab = id;
            // In a strip that scrolls (a phone), the tab chosen in sight.
            e.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest" });
          }}>{label}</button
        >
      {/each}
    </div>
  {/if}
  <!-- Every tab the same size, so switching doesn't make the window jump.
       The log form stays mounted, so switching keeps what's been typed. -->
  <div class="pane">
    {#if log}
      <div hidden={tab !== "log"}>
        {#if log.isNew}
          <label class="logname">
            Log name
            <input
              bind:value={logName}
              maxlength="80"
              placeholder="Leave blank for a name made for you: the park or summit and the date, or the contest and year"
              autocomplete="off"
            />
          </label>
        {/if}
        <LogSetupForm bind:this={form} {contests} initial={log.initial} isNew={log.isNew} />
      </div>
    {/if}
    {#if hasLookups}
      {#if isDevice(tab)}
        {@render device?.(tab)}
      {/if}
      {#if tab === "devices"}
        <PairingSettings
          onclusterlogin={(login) => {
            cluster.callsign = login;
            onclusterlogin?.(login);
          }}
        />
      {/if}
      <div hidden={tab === "log" || isDevice(tab) || tab === "devices"}>
        {#if tab === "integrations"}
          <div class="subtabs" role="tablist" aria-label="Integrations">
            {#each INTEGRATIONS.filter(([id]) => !isMobile || id !== "lotw") as [id, label] (id)}
              <button role="tab" aria-selected={integration === id} class:on={integration === id} onclick={() => (integration = id)} title={INTEGRATION_TIPS[id]}
                >{label}</button
              >
            {/each}
          </div>
        {/if}
        <LookupSettings
          {section}
          bind:qrz
          bind:cluster
          bind:clublog
          bind:chat
          bind:wsjtx
          bind:backup
          bind:lotw
          bind:eqsl
          bind:pnp
          bind:pota
          bind:protect
          stationCall={settings.station.callsign}
          logOpen={hasLog}
          {onlogchange}
          {onctychange}
          {oncodeschange}
        />
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={save}>{log?.isNew ? "Create log…" : "Save"}</button>
  {/snippet}
</Modal>

<style>
  .logname {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
    margin-bottom: 12px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    padding: 3px;
    margin-bottom: 14px;
    background: var(--readout-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    flex-wrap: wrap;
  }
  .subtabs {
    display: flex;
    gap: 2px;
    margin-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }
  .subtabs button {
    all: unset;
    cursor: pointer;
    padding: 4px 12px 6px;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
  }
  .subtabs button:hover {
    color: var(--fg);
  }
  .subtabs button.on {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }
  .subtabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .pane {
    height: min(560px, 62vh);
    overflow: auto;
  }
  .tabs button {
    all: unset;
    cursor: pointer;
    padding: 5px 12px;
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted);
    border-radius: calc(var(--radius) - 1px);
  }
  .tabs button:hover {
    color: var(--fg);
  }
  .tabs button.on {
    color: var(--panel);
    background: var(--accent);
  }
  .tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* A phone: the tabs in one row that scrolls sideways, and the pane as tall as the screen allows (the window
   * scrolls it). A phone's only (.mobile, on the window Modal makes), as the window itself is. */
  @media (max-width: 700px) {
    :global(.mobile) .tabs {
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
      position: sticky;
      top: -14px;
      z-index: 1;
    }
    :global(.mobile) .tabs button {
      flex: none;
      padding: 12px 14px;
      white-space: nowrap;
    }
    :global(.mobile) .tabs::-webkit-scrollbar,
    :global(.mobile) .subtabs::-webkit-scrollbar {
      display: none;
    }
    :global(.mobile) .subtabs {
      overflow-x: auto;
      scrollbar-width: none;
    }
    :global(.mobile) .subtabs button {
      flex: none;
      padding: 10px 12px;
      white-space: nowrap;
    }
    :global(.mobile) .pane {
      height: auto;
      overflow: visible;
    }
  }
</style>
