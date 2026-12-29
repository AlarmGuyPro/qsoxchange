<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import {
    api,
    errorText,
    formatFreq,
    type FlexRadio,
    type RigConfig,
    type RigKind,
    type RigModel,
    type RigStatus,
    type SerialPort,
    type BleRadio,
    type UsbDevice,
  } from "$lib/api";
  import { isMobile } from "$lib/platform";

  let {
    initial,
    status,
    onconnect,
    ondraft,
    onclose,
    inline = false,
  }: {
    initial: RigConfig;
    status: RigStatus;
    onconnect: (config: RigConfig) => void;
    /** On a tab of Settings: the radio as edited, for the window's Save to connect (its Cancel drops it). */
    ondraft?: (config: RigConfig | null) => void;
    onclose: () => void;
    /** Shown as a tab of Settings, not a window of its own. */
    inline?: boolean;
  } = $props();

  let config = $state<RigConfig>(untrack(() => $state.snapshot(initial)) as RigConfig);
  // On a tab of Settings: each change goes to the window, whose Save connects it. (Connect, at the foot of a long
  // pane, was missed: the window's Save, which didn't keep the radio, was the one tapped.)
  // Against the radio as it is now (after a Connect on this tab, that one), and cleared when they're alike again: going
  // by the radio as Settings opened, a field put back after a Connect wasn't kept, and one put back after an edit
  // still had the edit applied by Save.
  $effect(() => {
    if (!inline) return;
    const now = $state.snapshot(config) as RigConfig;
    const same = JSON.stringify(now) === JSON.stringify($state.snapshot(initial));
    untrack(() => ondraft?.(same ? null : now));
  });
  const connect = () => onconnect($state.snapshot(config) as RigConfig);

  const defaultPorts: Record<RigKind, number> = { none: 0, hamlib: 0, rigctld: 4532, flrig: 12345, tci: 50001, flex: 4992, ic705: 0, icom_usb: 0, yaesu_usb: 0 };

  // The IC-705 over Bluetooth: radios found nearby (and paired before), to choose from.
  let bleRadios = $state<BleRadio[] | null>(null);
  let bleLooking = $state(false);
  let bleError = $state("");
  async function findBle() {
    bleLooking = true;
    bleError = "";
    try {
      bleRadios = await api.bleScan();
      if (bleRadios.length === 1) pickBle(bleRadios[0]);
    } catch (e) {
      bleError = errorText(e);
    } finally {
      bleLooking = false;
    }
  }
  /** The IC-705's CI-V traffic, shown while its section is open (again every two seconds). */
  let traffic = $state<string[]>([]);
  let trafficOpen = $state(false);
  $effect(() => {
    if (!trafficOpen) return;
    const load = () => api.rigTraffic().then((t) => (traffic = t)).catch(() => {});
    load();
    const id = setInterval(load, 2000);
    return () => clearInterval(id);
  });
  /** Forget the IC-705 chosen: a second tap does it (a first only asks), so it isn't done by accident. */
  let forgetting = $state(false);
  let forgotten = $state(false);
  let forgetTimer: ReturnType<typeof setTimeout> | undefined;
  async function forgetBle() {
    if (!forgetting) {
      forgetting = true;
      clearTimeout(forgetTimer);
      forgetTimer = setTimeout(() => (forgetting = false), 4000);
      return;
    }
    forgetting = false;
    try {
      await api.bleForget();
    } catch (e) {
      bleError = errorText(e);
      return;
    }
    config.ble_address = "";
    config.ble_name = "";
    bleRadios = null;
    forgotten = true;
    // Kept so: the radio isn't reconnected to the one just forgotten.
    onconnect($state.snapshot(config) as RigConfig);
  }
  /** Choosing the IC-705 connects to it: there's nothing else to set first, so no Connect to go looking for. */
  function pickBle(r: BleRadio) {
    forgotten = false;
    config.ble_address = r.address;
    config.ble_name = r.name || "IC-705";
    connect();
  }
  const bauds = [4800, 9600, 19200, 38400, 57600, 115200];

  /** An Icom on the USB port (the Android app): its model, which gives its CI-V address (each model's own, as the
   * radio comes set), and the USB device found. */
  const ICOM_MODELS: [string, number][] = [
    ["IC-7100", 0x88],
    ["IC-7300", 0x94],
    ["IC-7610", 0x98],
    ["IC-9700", 0xa2],
    ["IC-705", 0xa4],
    ["IC-905", 0xac],
    ["IC-7851", 0x8e],
    ["IC-7600", 0x7a],
    ["IC-7410", 0x80],
    ["IC-9100", 0x7c],
    ["IC-7200", 0x76],
  ];
  const hex = (n: number) => `${n.toString(16).toUpperCase().padStart(2, "0")}h`;
  function pickModel(name: string) {
    config.icom_model = name === "Other" ? "Icom" : name;
    const known = ICOM_MODELS.find(([m]) => m === name);
    if (known) config.civ_address = known[1];
  }
  /** A CI-V address typed in hex (88, 88h, 0x88). */
  function setAddress(text: string) {
    const n = parseInt(text.trim().replace(/^0x/i, "").replace(/h$/i, ""), 16);
    if (n > 0 && n < 0xe0) config.civ_address = n;
  }
  /** A Yaesu on the USB port (the Android app): the newer ones, whose CAT QSOXchange speaks. */
  const YAESU_MODELS = ["FTX-1", "FTDX10", "FTDX101", "FT-710", "FT-991A", "FT-891"];
  let usbDevices = $state<UsbDevice[] | null>(null);
  let usbLooking = $state(false);
  let usbError = $state("");
  async function findUsb() {
    usbLooking = true;
    usbError = "";
    try {
      usbDevices = await api.usbList();
      if (usbDevices.length === 1) pickUsb(usbDevices[0]);
    } catch (e) {
      usbError = errorText(e);
    } finally {
      usbLooking = false;
    }
  }
  /** Choosing the radio connects to it, as for the IC-705. */
  function pickUsb(d: UsbDevice) {
    config.usb_device = d.id;
    config.usb_name = d.name;
    connect();
  }

  let models = $state<RigModel[]>([]);
  let modelsError = $state("");
  let ports = $state<SerialPort[]>([]);
  let search = $state("");
  let otherPort = $state(false);

  let modelName = $derived.by(() => {
    const m = models.find((x) => x.id === config.model);
    return m ? `${m.mfg} ${m.model}` : "";
  });
  let shownModels = $derived.by(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    return models.filter((m) => {
      const text = `${m.mfg} ${m.model} ${m.id}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
  });
  /** Common radios, a tap each: its Hamlib model, and what to set on it. A Yaesu's USB is two ports: CAT goes on the
   * Enhanced one (the Standard one keys PTT and CW), the classic wrong choice, so that one's picked where it can be
   * told. The FTX-1 is new in Hamlib 4.7, and its "beta" there. */
  type Common = { name: string; id: number; yaesu?: boolean; note: string };
  const ICOM_NOTE = "On the radio, set CI-V USB Baud Rate (MENU › SET › Connectors › CI-V) to the baud rate here, or Auto.";
  const YAESU_NOTE =
    "On the radio, set CAT RATE (in its menu) to the baud rate here. Its USB is two ports: choose the Enhanced one for CAT (the Standard one keys PTT and CW).";
  const COMMON: Common[] = [
    { name: "IC-7300", id: 3073, note: ICOM_NOTE },
    { name: "IC-7100", id: 3070, note: ICOM_NOTE },
    { name: "IC-705", id: 3085, note: ICOM_NOTE },
    { name: "IC-9700", id: 3081, note: ICOM_NOTE },
    { name: "IC-7610", id: 3078, note: ICOM_NOTE },
    { name: "FTDX-10", id: 1042, yaesu: true, note: YAESU_NOTE },
    { name: "FTX-1", id: 1051, yaesu: true, note: `${YAESU_NOTE} Hamlib lists the FTX-1 as beta: tell us if something doesn't work.` },
    { name: "FT-991A", id: 1035, yaesu: true, note: YAESU_NOTE },
    { name: "FT-710", id: 1049, yaesu: true, note: YAESU_NOTE },
    { name: "FTDX-101D", id: 1040, yaesu: true, note: YAESU_NOTE },
  ];
  /** The common radio chosen, if the model is one. */
  const common = $derived(COMMON.find((c) => c.id === config.model) ?? null);
  /** A common radio this Hamlib doesn't know (an older one, as a Linux distribution's may be). */
  let commonMissing = $state("");
  function pickCommon(c: Common) {
    commonMissing = "";
    if (models.length && !models.some((m) => m.id === c.id)) {
      commonMissing = `This computer's Hamlib doesn't know the ${c.name}: it needs Hamlib 4.7 or later (rigctl --version says which).`;
      return;
    }
    config.model = c.id;
    search = "";
    if (c.yaesu) {
      // The Enhanced port by its name (Windows), or its first interface (Linux's by-id names end -if00-port0).
      const enhanced = ports.find((p) => /enhanced/i.test(p.label)) ?? ports.find((p) => /cp210|silicon/i.test(p.label) && /if00/i.test(p.path));
      if (enhanced) {
        config.serial_port = enhanced.path;
        otherPort = false;
      }
    }
  }
  let portMissing = $derived(!!config.serial_port && !ports.some((p) => p.path === config.serial_port));

  async function loadHamlib() {
    modelsError = "";
    try {
      [models, ports] = await Promise.all([models.length ? models : api.rigModels(), api.serialPorts()]);
    } catch (e) {
      modelsError = errorText(e);
    }
  }

  let radios = $state<FlexRadio[] | null>(null);
  let finding = $state(false);
  let findError = $state("");

  async function findRadios() {
    finding = true;
    findError = "";
    try {
      radios = await api.flexDiscover();
      if (radios.length === 1) pickRadio(radios[0]);
    } catch (e) {
      findError = errorText(e);
    } finally {
      finding = false;
    }
  }

  function pickRadio(r: FlexRadio) {
    config.host = r.ip;
    config.port = r.port;
  }

  const radioLabel = (r: FlexRadio) =>
    [r.model, r.nickname, r.callsign].filter(Boolean).join(" · ") + ` (${r.ip})`;

  async function refreshPorts() {
    ports = await api.serialPorts();
  }

  $effect(() => {
    if (config.kind === "hamlib") untrack(loadHamlib);
  });

  /** A TCI server, FLRig or rigctld runs on a computer, most often this one; a FlexRadio is on the network. Switching
   * between them, the host isn't kept: the FlexRadio's own address, kept for TCI, was refused, and it didn't say why. */
  const ON_A_COMPUTER: RigKind[] = ["tci", "flrig", "rigctld"];
  const isLocal = (h: string) => ["127.0.0.1", "localhost", "::1"].includes(h.trim());
  let lastKind = untrack(() => config.kind);
  function kindChanged() {
    if (defaultPorts[config.kind]) config.port = defaultPorts[config.kind];
    if (ON_A_COMPUTER.includes(config.kind) && (lastKind === "flex" || !config.host.trim())) config.host = "127.0.0.1";
    else if (config.kind === "flex" && (ON_A_COMPUTER.includes(lastKind) || !config.host.trim()) && (isLocal(config.host) || !config.host.trim())) {
      config.host = "";
      findRadios();
    }
    lastKind = config.kind;
  }

  function portChanged(e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    otherPort = value === "";
    if (!otherPort) config.serial_port = value;
  }

  // macOS blocks local network access until the app is allowed in Privacy & Security.
  const isMac = navigator.userAgent.includes("Mac");
</script>

{#snippet civTraffic()}
  <details class="traffic" bind:open={trafficOpen}>
    <summary>{config.kind === "yaesu_usb" ? "CAT" : "CI-V"} traffic (for when something won't work)</summary>
    <p class="hint">
      What QSOXchange sent the radio (→) and what came back (←) when tuning, keying or sending CW, newest last:
      {config.kind === "yaesu_usb" ? "? is the radio's no (a command it didn't take)." : "FB is the radio's yes, FA its no."} A
      screenshot of this shows where it stopped.
    </p>
    {#if traffic.length}
      <pre class="mono">{traffic.join("\n")}</pre>
    {:else}
      <p class="hint">Nothing yet: tune from QSOXchange (a band, a mode or a frequency), then look again.</p>
    {/if}
  </details>
{/snippet}

<Modal title="Radio control" {onclose} {inline}>
  <div class="form">
    <label>
      Connect via
      <select bind:value={config.kind} onchange={kindChanged}>
        <option value="none">No radio (manual band and mode)</option>
        {#if isMobile}
          <option value="ic705">Icom IC-705 (Bluetooth)</option>
          <option value="icom_usb">Icom on USB (IC-7100, IC-7300, IC-9700…)</option>
          <option value="yaesu_usb">Yaesu on USB (FTX-1, FTDX10, FT-710, FT-991A, FT-891…)</option>
        {:else}
          <option value="hamlib">Radio on a USB or serial port (Hamlib)</option>
        {/if}
        <option value="rigctld">Hamlib rigctld already running</option>
        <option value="flrig">FLRig</option>
        <option value="tci">TCI (AetherSDR, cudaSDR, ExpertSDR, Thetis)</option>
        <option value="flex">FlexRadio (SmartSDR: 6000, 8000 and Aurora)</option>
      </select>
    </label>
    {#if config.kind === "hamlib"}
      {#if modelsError}
        <p class="bad">{modelsError}</p>
      {:else}
        <div class="common" role="group" aria-label="Common radios">
          <span class="muted small">Common radios</span>
          {#each COMMON as c (c.id)}
            <button type="button" class:on={config.model === c.id} onclick={() => pickCommon(c)}>{c.name}</button>
          {/each}
        </div>
        {#if commonMissing}<p class="bad">{commonMissing}</p>{/if}
        <label>
          Radio model {#if modelName}<span class="muted">— {modelName}</span>{/if}
          <input bind:value={search} placeholder="Search, e.g. 9700 or Yaesu" />
          <select class="models" size="7" bind:value={config.model}>
            {#each shownModels as m (m.id)}
              <option value={m.id}>{m.mfg} {m.model}</option>
            {/each}
          </select>
        </label>
        <div class="row">
          <label>
            Serial port
            <select value={otherPort ? "" : config.serial_port} onchange={portChanged}>
              {#if !config.serial_port && !otherPort}
                <option value={config.serial_port} disabled>Choose…</option>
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
          <button class="refresh" onclick={refreshPorts} title="Look for serial ports again">Refresh</button>
        </div>
        {#if otherPort}
          <label>
            Port name
            <input class="mono" bind:value={config.serial_port} placeholder="/dev/ttyUSB0 or COM3" />
          </label>
        {/if}
        <div class="row">
          <label>
            Baud rate
            <select bind:value={config.baud}>
              <option value={0}>Radio's default</option>
              {#each bauds as b (b)}
                <option value={b}>{b}</option>
              {/each}
            </select>
          </label>
          <label>
            Poll interval (ms)
            <input type="number" bind:value={config.poll_ms} min="100" max="5000" step="100" />
          </label>
        </div>
        <label>
          Extra rigctld options
          <input class="mono" bind:value={config.rigctld_args} placeholder="optional, e.g. --set-conf=civaddr=0xA2" />
        </label>
        <div class="row">
          <label class="check" title="Let WSJT-X, JTDX or another program use the radio through QSOXchange, instead of OmniRig or its own connection">
            <input type="checkbox" bind:checked={config.share} />
            Share the radio with WSJT-X / JTDX
          </label>
          <label title="The port they connect to: Hamlib's usual is 4532">
            On port
            <input type="number" bind:value={config.share_port} min="1024" max="65535" disabled={!config.share} />
          </label>
        </div>
        {#if common}<p class="hint"><b>{common.name}:</b> {common.note}</p>{/if}
        <p class="hint">
          QSOXchange runs Hamlib's rigctld for you while connected. If the radio doesn't answer, set the baud rate to
          match the radio's CAT or CI-V USB setting.
        </p>
        {#if config.share}
          <p class="hint">
            In WSJT-X or JTDX, under Settings › Radio, set Rig to <b>Hamlib NET rigctl</b>, Network Server to
            <span class="mono">127.0.0.1:{config.share_port}</span> and PTT Method to <b>CAT</b>. Start QSOXchange and
            connect the radio first. Only programs on this computer can connect.
          </p>
        {/if}
      {/if}
    {:else if config.kind === "ic705"}
      <div class="row">
        <label>
          Radio
          <input readonly value={config.ble_address ? `${config.ble_name || "IC-705"} (${config.ble_address})` : "None chosen yet"} />
        </label>
        <button class="refresh" onclick={findBle} disabled={bleLooking} title="Look for the IC-705 over Bluetooth">
          {bleLooking ? "Looking…" : "Find my IC-705"}
        </button>
      </div>
      {#if config.ble_address}
        <button class="forget" class:arm={forgetting} onclick={forgetBle} title="Forget this IC-705, and pair with it afresh">
          {forgetting ? "Tap again to forget it" : "Forget this IC-705"}
        </button>
      {/if}
      {#if forgotten}
        <p class="hint">
          Forgotten. Find my IC-705 and choose it to connect again: the radio still knows QSOXchange. Only if you deleted
          QSOXchange on the radio, put it in Pairing Reception first (MENU › SET › Bluetooth Set).
        </p>
      {/if}
      {#if bleError}
        <p class="bad">{bleError}</p>
      {:else if bleRadios && bleRadios.length === 0}
        <p class="bad">No IC-705 answered. Check its Bluetooth is on (MENU › SET › Bluetooth Set › Bluetooth: ON) and it's close by.</p>
      {:else if bleRadios && bleRadios.length > 1}
        <div class="radios">
          {#each bleRadios as r (r.address)}
            <button class:on={r.address === config.ble_address} onclick={() => pickBle(r)}>{r.name || "Icom radio"} · {r.address}</button>
          {/each}
        </div>
      {/if}
      <label>
        Poll interval (ms)
        <input type="number" bind:value={config.poll_ms} min="100" max="5000" step="100" />
      </label>
      <p class="hint">
        The first time: on the IC-705, MENU › SET › Bluetooth Set › &lt;&lt;Pairing Reception&gt;&gt;, then Find my IC-705
        here (choosing it connects), and accept QSOXchange on the radio. From then on it connects by itself. QSOXchange follows the
        radio's frequency and mode, keys it, and sends CW with its keyer (in CW, with break-in on).
      </p>
      <p class="hint">
        Won't connect? The radio takes one Bluetooth data link at a time: disconnect any other phone or app using it.
        Turning the radio's Bluetooth off and on clears a stuck link. If the CI-V traffic below shows only → lines, the radio
        doesn't know this phone: put it in Pairing Reception, and it lets QSOXchange in on the next try.
      </p>
      {@render civTraffic()}
    {:else if config.kind === "icom_usb"}
      <label>
        Radio model
        <select value={config.icom_model ?? "IC-7100"} onchange={(e) => pickModel(e.currentTarget.value)}>
          {#each ICOM_MODELS as [name, address] (name)}<option value={name}>{name} (CI-V {hex(address)})</option>{/each}
          <option value="Other">Another Icom</option>
        </select>
      </label>
      <div class="row">
        <label title="The radio's CI-V address, in hex: MENU › SET › Connectors › CI-V › CI-V Address">
          CI-V address
          <input class="mono" value={hex(config.civ_address ?? 0x88)} onchange={(e) => setAddress(e.currentTarget.value)} maxlength="3" />
        </label>
        <label>
          USB baud rate
          <select bind:value={config.baud}>
            <option value={0}>19200 (the radio's usual)</option>
            {#each bauds as b (b)}<option value={b}>{b}</option>{/each}
          </select>
        </label>
      </div>
      <div class="row">
        <label>
          Radio
          <input readonly value={config.usb_device ? `${config.usb_name || "USB radio"} (${config.usb_device})` : "None chosen yet"} />
        </label>
        <button class="refresh" onclick={findUsb} disabled={usbLooking} title="Look for the radio on the USB port">
          {usbLooking ? "Looking…" : "Find my radio"}
        </button>
      </div>
      {#if usbError}
        <p class="bad">{usbError}</p>
      {:else if usbDevices && usbDevices.length === 0}
        <p class="bad">Nothing on the USB port. Check the cable carries data (not a charging-only one), and the radio is on.</p>
      {:else if usbDevices && usbDevices.length > 1}
        <div class="radios">
          {#each usbDevices as d (d.id)}
            <button class:on={d.id === config.usb_device} onclick={() => pickUsb(d)}>{d.name} · {d.id}</button>
          {/each}
        </div>
      {/if}
      <label>
        Poll interval (ms)
        <input type="number" bind:value={config.poll_ms} min="100" max="5000" step="100" />
      </label>
      <p class="hint">
        Plug the radio into the phone's USB port (a USB-C to USB-B cable for an IC-7100, or an OTG adapter), Find my radio,
        and choose it: that connects, and Android asks the first time whether QSOXchange may use it. On the IC-7100,
        MENU › SET › Connectors › CI-V: CI-V USB Baud Rate to match the rate here (or Auto), CI-V Address
        {hex(config.civ_address ?? 0x88)}, and CI-V Transceive ON, so turning the dial shows here at once. QSOXchange follows
        the radio's frequency and mode, tunes it, keys it, and sends CW with its keyer.
      </p>
      {@render civTraffic()}
    {:else if config.kind === "yaesu_usb"}
      <div class="row">
        <label>
          Radio model
          <select bind:value={config.yaesu_model}>
            {#each YAESU_MODELS as m (m)}<option value={m}>{m}</option>{/each}
            <option value="Yaesu">Another Yaesu</option>
          </select>
        </label>
        <label title="The radio's CAT RATE: MENU › OPERATION SETTING › GENERAL (CAT-1 RATE on the FTX-1)">
          CAT rate
          <select bind:value={config.baud}>
            <option value={0}>38400 (as set on the radio)</option>
            {#each bauds as b (b)}<option value={b}>{b}</option>{/each}
          </select>
        </label>
      </div>
      <div class="row">
        <label>
          Radio
          <input readonly value={config.usb_device ? `${config.usb_name || "USB radio"} (${config.usb_device})` : "None chosen yet"} />
        </label>
        <button class="refresh" onclick={findUsb} disabled={usbLooking} title="Look for the radio on the USB port">
          {usbLooking ? "Looking…" : "Find my radio"}
        </button>
      </div>
      {#if usbError}
        <p class="bad">{usbError}</p>
      {:else if usbDevices && usbDevices.length === 0}
        <p class="bad">Nothing on the USB port. Check the cable carries data (not a charging-only one), and the radio is on.</p>
      {:else if usbDevices && usbDevices.length > 1}
        <div class="radios">
          {#each usbDevices as d (d.id)}
            <button class:on={d.id === config.usb_device} onclick={() => pickUsb(d)}>{d.name} · {d.id}</button>
          {/each}
        </div>
      {/if}
      <label>
        Poll interval (ms)
        <input type="number" bind:value={config.poll_ms} min="100" max="5000" step="100" />
      </label>
      <p class="hint">
        Plug the radio's USB port into the phone (a USB-C cable for the FTX-1, or USB-B with an OTG adapter), Find my
        radio, and choose it: that connects, and Android asks the first time whether QSOXchange may use it. On the radio,
        set the CAT rate to match the one here (MENU › OPERATION SETTING › GENERAL › CAT RATE; CAT-1 RATE on the FTX-1).
        QSOXchange follows the radio's frequency and mode, tunes it and keys it. CW from QSOXchange's keyer isn't sent
        through a Yaesu's CAT: use the radio's own keyer memories.
      </p>
      {@render civTraffic()}
    {:else if config.kind !== "none"}
      <div class="row">
        <label>Host <input bind:value={config.host} /></label>
        <label>Port <input type="number" bind:value={config.port} min="1" max="65535" /></label>
        {#if config.kind === "flex"}
          <button class="refresh" onclick={findRadios} disabled={finding} title="Listen for FlexRadios on this network">
            {finding ? "Looking…" : "Find radios"}
          </button>
        {/if}
      </div>
      {#if config.kind === "flex"}
        {#if findError}
          <p class="bad">{findError}</p>
        {:else if radios && radios.length === 0}
          <p class="bad">
            No FlexRadio answered. Check it's switched on and on the same network, or enter its IP address.
            {#if isMac}
              On a Mac, also check QSOXchange is turned on in System Settings → Privacy &amp; Security → Local Network.
            {/if}
          </p>
        {:else if radios && radios.length > 1}
          <label>
            Radio
            <select onchange={(e) => pickRadio(radios![+(e.currentTarget as HTMLSelectElement).value])}>
              {#each radios as r, i (r.ip + r.port)}
                <option value={i} selected={r.ip === config.host}>{radioLabel(r)}</option>
              {/each}
            </select>
          </label>
        {:else if radios && radios.length === 1}
          <p class="status">Found {radioLabel(radios[0])}</p>
        {/if}
      {/if}
      {#if config.kind === "tci" || config.kind === "flex"}
        <label class="check">
          <input type="checkbox" bind:checked={config.spots} />
          Mark logged contacts on the SDR's band display
        </label>
      {:else}
        <label>
          Poll interval (ms)
          <input type="number" bind:value={config.poll_ms} min="100" max="5000" step="100" />
        </label>
      {/if}
      {#if config.kind === "tci"}
        <p class="hint">
          Enable the TCI server in your SDR software. cudaSDR listens on port 50001, ExpertSDR on 40001. Host is the
          computer the SDR software runs on (127.0.0.1 if it's this one), not the radio's address. The SDR pushes frequency
          and mode changes, so the entry line follows the radio instantly, and voice messages go to it over TCI, with no
          sound device to set up.
        </p>
      {:else if config.kind === "flex"}
        <p class="hint">
          QSOXchange talks to the radio directly over the network (SmartSDR API, port 4992) and follows the transmit
          slice. SmartSDR or another client must have a slice open. No SmartSDR CAT or DAX needed.
        </p>
      {:else if config.kind === "rigctld"}
        <p class="hint">
          For a rigctld you start yourself, e.g. on another computer:
          <code>rigctld -m 3073 -r /dev/ttyUSB0 -s 19200</code> (on Windows use the COM port, e.g. <code>-r COM3</code>).
          Run <code>rigctl -l</code> to find your radio's model number.
        </p>
      {:else}
        <p class="hint">Start FLRig and configure your radio in it; QSOXchange reads the frequency and mode over XML-RPC.</p>
      {/if}
    {/if}
    <p class="status">
      Status:
      {#if status.connected && status.freq_hz == null}
        <span class="ok">connected</span> — no slice active. Open a slice in SmartSDR to follow it.
      {:else if status.connected}
        <span class="ok">connected</span> — {formatFreq(status.freq_hz)} kHz {status.rig_mode ?? ""}
      {:else if status.error}
        <span class="bad">{status.error}</span>
      {:else}
        not connected
      {/if}
    </p>
  </div>

  {#snippet footer()}
    {#if !inline}<button onclick={onclose}>Close</button>{/if}
    <button class="primary" onclick={connect}>
      {config.kind === "none" ? "Disconnect" : "Connect"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
  }
  .traffic pre {
    max-height: 18em;
    overflow: auto;
    font-size: 0.75rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    background: var(--readout-bg);
    padding: 8px;
    border-radius: 6px;
  }
  .traffic summary {
    cursor: pointer;
    color: var(--label);
  }
  .forget {
    align-self: flex-start;
  }
  .forget.arm {
    border-color: var(--bad);
    color: var(--bad);
  }
  .common {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .common button {
    padding: 3px 10px;
    font-size: 0.8rem;
  }
  .common button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .small {
    font-size: 0.8rem;
  }
  .radios {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .radios button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  .row {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 8px;
    align-items: end;
  }
  .models {
    font-size: 0.85rem;
  }
  .refresh {
    justify-self: start;
  }
  .hint {
    font-size: 0.8rem;
    color: var(--muted);
    margin: 0;
  }
  .muted {
    color: var(--muted);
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
</style>
