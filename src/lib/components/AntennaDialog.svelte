<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Modal from "./Modal.svelte";
  import { bandOfKhz } from "$lib/bands";
  import {
    ANTENNA_STATUS_EVENT,
    api,
    errorText,
    type AntennaConfig,
    type AntennaDirection,
    type AntennaStatus,
    type SerialPort,
  } from "$lib/api";

  let {
    initial,
    radioHz,
    onconnect,
    onclose,
    inline = false,
  }: {
    initial: AntennaConfig;
    /** The radio's frequency, when it's connected: for Tune to the radio. */
    radioHz: number | null;
    onconnect: (config: AntennaConfig) => void;
    onclose: () => void;
    /** Shown as a tab of Settings, not a window of its own. */
    inline?: boolean;
  } = $props();

  let config = $state<AntennaConfig>(untrack(() => $state.snapshot(initial)) as AntennaConfig);
  let status = $state<AntennaStatus>({
    set_up: false,
    connected: false,
    firmware: null,
    freq_khz: null,
    direction: null,
    moving: false,
    progress: null,
    min_mhz: null,
    max_mhz: null,
    off: false,
    busy_setup: false,
    tracking: null,
    error: null,
  });
  let said = $state("");
  let saidBad = $state(false);
  let ports = $state<SerialPort[]>([]);
  let otherPort = $state(false);
  let retractArmed = $state(false);
  let calibrateArmed = $state(false);

  onMount(() => {
    api.antennaStatus().then((s) => (status = s)).catch(() => {});
    api.serialPorts().then((p) => (ports = p)).catch(() => {});
    const unlisten = listen<AntennaStatus>(ANTENNA_STATUS_EVENT, (e) => (status = e.payload));
    return () => void unlisten.then((f) => f());
  });

  let portMissing = $derived(!!config.serial_port && !ports.some((p) => p.path === config.serial_port));
  let radioKhz = $derived(radioHz ? Math.round(radioHz / 1000) : null);
  /** Changed here but not yet connected with. */
  let changed = $derived(JSON.stringify($state.snapshot(config)) !== JSON.stringify($state.snapshot(initial)));
  let ready = $derived(status.connected && !status.off && !status.busy_setup);

  const DIRECTIONS: [AntennaDirection, string, string][] = [
    [0, "Normal", "Beam forward, as the antenna is mounted"],
    [1, "180°", "Beam backwards, without turning the rotator: the elements swap round"],
    [2, "Both ways", "Bidirectional: forward and back at once"],
    [3, "¾ wave", "A SteppIR vertical at ¾ wavelength, for a lower angle on the higher bands"],
  ];
  /** The controller set up (and connected with): what its window shows. */
  let steppir = $derived(initial.kind === "steppir");
  let directions = $derived(DIRECTIONS.filter(([d]) => d !== 3 || steppir));
  let name = $derived(config.kind === "steppir" ? "SteppIR" : "UltraBeam");
  const bauds = [1200, 4800, 9600, 19200];

  function portChanged(e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    otherPort = value === "";
    if (!otherPort) config.serial_port = value;
  }

  async function act(what: () => Promise<void>, done: string) {
    try {
      await what();
      said = done;
      saidBad = false;
    } catch (e) {
      said = errorText(e);
      saidBad = true;
    }
  }

  function retract() {
    if (!retractArmed) {
      retractArmed = true;
      setTimeout(() => (retractArmed = false), 4000);
      return;
    }
    retractArmed = false;
    act(api.antennaRetract, "Retracting the elements");
  }

  function calibrate() {
    if (!calibrateArmed) {
      calibrateArmed = true;
      setTimeout(() => (calibrateArmed = false), 4000);
      return;
    }
    calibrateArmed = false;
    act(api.antennaCalibrate, "Calibrating: the elements go home, then back out");
  }

  const mhz = (khz: number) => (khz / 1000).toFixed(3);

  /** The settings to connect with: an emptied range box is no limit (0), as the settings file keeps it. */
  function cleaned(): AntennaConfig {
    const c = $state.snapshot(config) as AntennaConfig;
    return { ...c, min_mhz: Number(c.min_mhz) || 0, max_mhz: Number(c.max_mhz) || 0 };
  }
</script>

<Modal title="Antenna control" {onclose} {inline}>
  <div class="form">
    <label>
      Controller
      <select bind:value={config.kind}>
        <option value="none">No antenna controller</option>
        <option value="ultrabeam">UltraBeam (RCU-06) on a USB port</option>
        <option value="steppir">SteppIR (SDA 100 or SDA 2000) on a serial or USB port</option>
      </select>
    </label>

    {#if config.kind !== "none"}
      <div class="row">
        <label title={config.kind === "steppir" ? "The serial port on the controller's Data Out lead, or the SDA 2000's USB port" : "The port the RCU-06's USB lead shows up as"}>
          Port
          <select value={otherPort ? "" : config.serial_port} onchange={portChanged}>
            {#if !config.serial_port && !otherPort}
              <option value="" disabled selected>Choose…</option>
            {/if}
            {#each ports as p (p.path)}
              <option value={p.path}>{p.label}</option>
            {/each}
            {#if portMissing && !otherPort}
              <option value={config.serial_port}>{config.serial_port} (not found)</option>
            {/if}
            <option value="">Other…</option>
          </select>
        </label>
        <button class="refresh" onclick={async () => (ports = await api.serialPorts())} title="Look for ports again">Refresh</button>
      </div>
      {#if otherPort}
        <label>
          Port name
          <input class="mono" bind:value={config.serial_port} placeholder="COM5 or /dev/cu.usbserial-1410" spellcheck="false" />
        </label>
      {/if}
      {#if config.kind === "steppir"}
        <label title="The same as the controller's own baud rate setting">
          Baud rate
          <select bind:value={config.baud}>
            {#each bauds as b (b)}<option value={b}>{b}</option>{/each}
          </select>
        </label>
      {/if}
      <div class="row">
        <label class="check" title="When the radio stays on a new frequency for a moment, send it to the antenna">
          <input type="checkbox" bind:checked={config.follow} />
          Follow the radio's frequency
        </label>
        <label title="How far the radio must move from where the antenna is tuned before it retunes: fewer motor moves">
          Retune after (kHz)
          <input type="number" bind:value={config.step_khz} min="1" max="500" step="5" disabled={!config.follow} />
        </label>
      </div>
      <div class="row">
        <label
          title="The lowest frequency the antenna covers, in MHz: following the radio stays above it, and Tune refuses below it. Empty or 0 for no limit."
        >
          Only from (MHz)
          <input type="number" bind:value={config.min_mhz} min="0" max="60" step="0.1" placeholder="any" />
        </label>
        <label title="The highest frequency the antenna covers, in MHz. Empty or 0 for no limit.">
          to (MHz)
          <input type="number" bind:value={config.max_mhz} min="0" max="60" step="0.1" placeholder="any" />
        </label>
      </div>
    {/if}

    {#if status.set_up && !changed}
      <h4>Antenna</h4>
      <div class="readout">
        {#if status.connected}
          <div>
            <span class="big mono">{status.freq_khz ? mhz(status.freq_khz) : "—"}</span>
            <span class="muted">
              {status.freq_khz ? `MHz${bandOfKhz(status.freq_khz) ? ` · ${bandOfKhz(status.freq_khz)}` : ""}` : "retracted"}
            </span>
          </div>
          {#if status.moving}
            <div class="progress" title="The elements are moving">
              <div style:width="{status.progress ?? 0}%"></div>
            </div>
            <span class="warn">Moving{status.progress != null ? ` ${status.progress}%` : ""}…</span>
          {:else if status.off}
            <span class="muted">The controller is switched off</span>
          {:else if status.busy_setup}
            <span class="muted">{steppir ? "The controller is homing or calibrating the elements" : "The controller is in one of its setup screens"}</span>
          {:else if status.tracking === false}
            <span class="warn" title="As after Retract: Tune to the radio brings the elements out and turns frequency changes back on"
              >Not taking frequency changes</span
            >
          {:else}
            <span class="ok">Ready</span>
          {/if}
        {:else if status.error}
          <span class="bad">{status.error}</span>
        {:else}
          <span class="muted">Connecting…</span>
        {/if}
      </div>

      <div class="dirs" role="group" aria-label="Direction">
        {#each directions as [d, label, tip] (d)}
          <button class:on={status.direction === d} disabled={!ready} title={tip} onclick={() => act(() => api.antennaDirection(d), `${label}: moving the elements`)}>
            {label}
          </button>
        {/each}
      </div>
      <div class="actions">
        <button
          disabled={!ready || !radioKhz}
          title={radioKhz ? `Tune the antenna to the radio, ${mhz(radioKhz)} MHz, now` : "No radio connected"}
          onclick={() => radioKhz && act(() => api.antennaTune(radioKhz), `Tuning to ${mhz(radioKhz)} MHz`)}
        >
          Tune to the radio{radioKhz ? ` (${mhz(radioKhz)})` : ""}
        </button>
        <button
          class:arm={retractArmed}
          disabled={!status.connected || status.off}
          title="Pull the elements in, as before a storm or lowering the antenna; tune to a frequency to bring them out again"
          onclick={retract}
        >
          {retractArmed ? "Sure? Click again" : "Retract elements"}
        </button>
        {#if steppir}
          <button
            class:arm={calibrateArmed}
            disabled={!status.connected}
            title="Home the elements and send them back out, to put the controller back in step with them: after the power went off while they were out or moving"
            onclick={calibrate}
          >
            {calibrateArmed ? "Sure? Click again" : "Calibrate"}
          </button>
        {/if}
      </div>
      {#if said}<p class="status" class:bad={saidBad} class:ok={!saidBad}>{said}</p>{/if}
      {#if status.connected}
        <p class="muted small">
          {steppir ? `SteppIR ${status.firmware ?? ""}` : `RCU-06 firmware ${status.firmware}`}{status.min_mhz != null
            ? ` · tunes ${status.min_mhz} to ${status.max_mhz} MHz`
            : ""}
        </p>
      {/if}
    {/if}

    {#if config.kind === "steppir"}
      <p class="hint">
        Connect a computer serial port (or a USB serial lead) to the controller's <b>Data Out</b> port with a null-modem
        lead that has <b>only three wires</b>: TX, RX and ground (the other pins carry 5 volts). An SDA 2000 can use its
        USB port instead. Set the baud rate here to the controller's, and have the controller in AutoTrack (General
        Frequency) mode. Retracting the elements turns AutoTrack off until the antenna is next tuned.
      </p>
    {/if}
    {#if config.kind === "ultrabeam"}
      <p class="hint">Connect the RCU-06's USB port to this computer.</p>
    {/if}
    {#if config.kind !== "none"}
      <p class="hint">
        With <b>Follow the radio's frequency</b>, the antenna is retuned
        when the radio has stayed on a frequency for a moment and moved further than the step above from where the
        antenna is, from any radio QSOXchange controls (Hamlib, FLRig, FlexRadio or TCI). If the {name} controller also
        follows the radio over its own radio lead, turn one of the two off, so they don't both drive it. Following waits while
        the radio is transmitting (most radios say so; TX shows in the title bar) and while the keyer sends.
        {config.kind === "steppir"
          ? "A SteppIR doesn't say what it covers: set the range above (13.8 to 54 for a 20 to 6 m yagi) so it isn't sent a band it can't tune."
          : "The UltraBeam says what it covers, so the range above is only needed to narrow it."}
      </p>
    {/if}
  </div>

  {#snippet footer()}
    {#if !inline}<button onclick={onclose}>Close</button>{/if}
    <button class="primary" onclick={() => onconnect(cleaned())} disabled={config.kind !== "none" && !config.serial_port.trim()}>
      {config.kind === "none" ? "Disconnect" : "Connect"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: min(480px, 80vw);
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
    gap: 6px;
  }
  .row {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 8px;
    align-items: end;
  }
  .refresh {
    justify-self: start;
  }
  h4 {
    margin: 6px 0 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--label);
  }
  .readout {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
    font-size: 0.85rem;
  }
  .big {
    font-size: 1.6rem;
    color: var(--readout-fg);
  }
  .progress {
    flex: 0 0 120px;
    height: 8px;
    border-radius: 4px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    overflow: hidden;
  }
  .progress div {
    height: 100%;
    background: var(--warn);
    transition: width 0.3s;
  }
  .dirs {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .dirs button.on {
    border-color: var(--accent);
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--panel));
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .arm {
    border-color: var(--bad);
    color: var(--bad);
  }
  .hint {
    font-size: 0.8rem;
    color: var(--muted);
    margin: 0;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
    margin: 0;
  }
  .status {
    margin: 0;
    font-size: 0.85rem;
  }
  .ok {
    color: var(--ok);
  }
  .warn {
    color: var(--warn);
  }
  .bad {
    color: var(--bad);
  }
</style>
