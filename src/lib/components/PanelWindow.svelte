<script lang="ts">
  import { onMount } from "svelte";
  import { loadWorked } from "$lib/needed.svelte";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import ScorePanel, { PANEL_TITLES, type PanelId } from "./ScorePanel.svelte";
  import MissionControl from "./MissionControl.svelte";
  import MiniHud from "./MiniHud.svelte";
  import OperatorHud from "./OperatorHud.svelte";
  import { isMyCall } from "$lib/contestinfo";
  import { spotAllowed } from "$lib/spotfilter";
  import {
    api,
    applyChange,
    CLUSTER_SPOT_EVENT,
    CLUSTER_STATUS_EVENT,
    GO_TO_BAND_EVENT,
    LOG_CHANGED_EVENT,
    LOOKUP_SPOT_EVENT,
    OPEN_SETTINGS_EVENT,
    HEARD_REPORTS_EVENT,
    HEARD_STATUS_EVENT,
    type HeardReport,
    type HeardStatus,
    TYPED_PLACE_EVENT,
    USE_SPOT_EVENT,
    type Changed,
    type ClusterStatus,
    type LogView,
    type Place,
    type Settings,
    type Spot,
  } from "$lib/api";

  /** One panel popped out of the main window. */
  let { id }: { id: PanelId | "mission" | "hud" | "ophud" } = $props();
  const KEEP_SPOTS = 8000;

  let view = $state<LogView | null>(null);
  let settings = $state<Settings | null>(null);
  let spots = $state<Spot[]>([]);
  /** Where the call being typed in the main window is, for the map's path to it. */
  let place = $state<Place | null>(null);
  let heard = $state<HeardReport[]>([]);
  let heardStatus = $state<HeardStatus | null>(null);
  let clusterStatus = $state<ClusterStatus>({ connected: false, node: "", error: null, clash: null });

  async function reload() {
    view = await api.getLog();
    loadWorked();
  }

  onMount(() => {
    document.title = `QSOXchange · ${id === "mission" ? "Mission control" : id === "hud" ? "HUD" : id === "ophud" ? "Operators" : (PANEL_TITLES[id] ?? "Panel")}`;
    const unlisten = [
      // A contact logged, edited or deleted arrives as just what changed; anything else (another log,
      // a new setup) as nothing, and the log is fetched again.
      listen<Changed | null>(LOG_CHANGED_EVENT, (e) => {
        if (e.payload && view) view = applyChange(view, e.payload);
        else reload();
      }),
      listen<Spot>(CLUSTER_SPOT_EVENT, (e) => (spots = [...spots.slice(-(KEEP_SPOTS - 1)), e.payload])),
      listen<ClusterStatus>(CLUSTER_STATUS_EVENT, (e) => (clusterStatus = e.payload)),
      listen<Place | null>(TYPED_PLACE_EVENT, (e) => (place = e.payload)),
      listen<HeardReport[]>(HEARD_REPORTS_EVENT, (e) => (heard = [...heard, ...e.payload].slice(-5000))),
      listen<HeardStatus>(HEARD_STATUS_EVENT, (e) => (heardStatus = e.payload)),
    ];
    (async () => {
      settings = await api.getSettings();
      await reload();
      spots = await api.clusterSpots();
      clusterStatus = await api.clusterStatus();
      heard = await api.heardReports();
      heardStatus = await api.heardStatus();
    })();
    return () => unlisten.forEach((u) => u.then((f) => f()));
  });
</script>

{#if id === "hud" || id === "ophud"}
  {#if view}
    {#if id === "hud"}<MiniHud {view} />{:else}<OperatorHud {view} />{/if}
  {:else}
    <p class="empty">No log is open.</p>
  {/if}
{:else if id === "mission"}
  {#if view}
    <MissionControl
      {view}
      spots={settings ? spots.filter((s) => spotAllowed(s, settings!.cluster, view?.setup.station.callsign ?? "")) : spots}
      {heard}
      {heardStatus}
      ownSpots={spots.filter((s) => isMyCall(s.call, view?.setup.station.callsign ?? ""))}
      onspot={(s) => emit(USE_SPOT_EVENT, s)}
    />
  {:else}
    <p class="empty">No log is open.</p>
  {/if}
{:else}
<div class="win">
<!-- Closing the window puts the panel back in the main window. -->
<button class="back" onclick={() => getCurrentWindow().close()} title="Close this window and put the panel back in the main window">
  <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
    <path d="M7 14H2V9M2 14l6.5-6.5M4 7V2h10v10H9" fill="none" stroke="currentColor" stroke-width="1.5" />
  </svg>
  Pop back in
</button>
<!-- The main window can be hard to find again on a Mac (minimised, or left on a screen since unplugged): here it is. -->
<button class="back" onclick={() => api.showMainWindow()} title="Bring the main QSOXchange window back in front">
  <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
    <path d="M2 3h12v10H2zM2 6h12" fill="none" stroke="currentColor" stroke-width="1.5" />
  </svg>
  Show main window
</button>

{#if view}
  <ScorePanel
    {view}
    check={null}
    rows={view.qsos}
    range={{ from: "", to: "" }}
    spots={settings ? spots.filter((s) => spotAllowed(s, settings!.cluster, view?.setup.station.callsign ?? '')) : spots}
    {clusterStatus}
    only={id as PanelId}
    {place}
    {heard}
    {heardStatus}
    ownSpots={spots.filter((s) => isMyCall(s.call, view?.setup.station.callsign ?? ''))}
    chat={settings?.chat ?? null}
    stationCall={view.setup.station.callsign}
    onspot={(s) => emit(USE_SPOT_EVENT, s)}
    onband={(b) => emit(GO_TO_BAND_EVENT, b)}
    onlookup={(s) => emit(LOOKUP_SPOT_EVENT, s)}
    onsettings={() => emit(OPEN_SETTINGS_EVENT, "cluster")}
    alertSpotted={settings?.cluster.alert_spotted ?? true}
  />
{:else}
  <p class="empty">No log is open.</p>
{/if}
</div>
{/if}

<style>
  /* The bar on top, and the panel taking the rest of the window. */
  .win {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .win > :global(aside.alone) {
    height: auto;
    flex: 1;
    min-height: 0;
  }
  .back {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 4px 10px;
    font-size: 0.75rem;
    color: var(--muted);
    cursor: pointer;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .back:hover,
  .back:focus-visible {
    color: var(--accent);
    background: var(--hover);
  }
  :global(body) {
    background: var(--bg);
  }
  .empty {
    padding: 16px;
    color: var(--muted);
  }
</style>
