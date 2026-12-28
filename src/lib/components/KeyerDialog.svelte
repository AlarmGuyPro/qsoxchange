<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import LevelMeter from "./LevelMeter.svelte";
  import {
    api,
    cwKeyId,
    errorText,
    expandCw,
    recordingName,
    CW_MAX_WPM,
    CW_MIN_WPM,
    KEYER_STATUS_EVENT,
    type KeyerConfig,
    type KeyerInfo,
    type KeyerStatus,
    type KeySet,
    type SerialPort,
  } from "$lib/api";

  let {
    initial,
    radioConnected,
    tci = false,
    mycall = "",
    cwFirst = false,
    inline = false,
    ondraft,
    onsave,
    onclose,
  }: {
    initial: KeyerConfig;
    radioConnected: boolean;
    /** The radio is connected by TCI, which carries the message audio itself. */
    tci?: boolean;
    /** My callsign, for trying CW messages out. */
    mycall?: string;
    /** Open on the CW messages (the entry line is in CW). */
    cwFirst?: boolean;
    /** A tab of Settings: saved by the window's Save, with the rest (`ondraft` hands over each change). */
    inline?: boolean;
    /** On a tab of Settings: the keyer as edited, for the window's Save to keep (its Cancel drops it). */
    ondraft?: (config: KeyerConfig | null) => void;
    onsave: (config: KeyerConfig) => void;
    onclose: () => void;
  } = $props();

  let config = $state<KeyerConfig>(untrack(() => $state.snapshot(initial)) as KeyerConfig);
  let info = $state<KeyerInfo | null>(null);
  // On a tab of Settings: each change goes to the window, whose Save keeps it with the rest. (A Save keyer button of
  // its own was missed: the window's Save, which didn't keep the keyer, was the one used.)
  // Against the keyer as it is now (recording or testing a message saves it), and cleared when they're alike again:
  // an edit put back was still kept by Save.
  $effect(() => {
    if (!inline) return;
    const now = $state.snapshot(config) as KeyerConfig;
    const same = JSON.stringify(now) === JSON.stringify($state.snapshot(initial));
    untrack(() => ondraft?.(same ? null : now));
  });
  let status = $state<KeyerStatus>({ playing: null, recording: null, finished: null, error: null });
  let tab = $state<KeySet>("run");
  /** Voice messages or CW. */
  let kind = $state<"voice" | "cw">(untrack(() => (cwFirst ? "cw" : "voice")));
  let ports = $state<SerialPort[]>([]);
  let message = $state("");

  let cwList = $derived(tab === "run" ? config.cw.run : config.cw.sp);

  /** A CW message as it would go out: `!` and `{EXCH}` filled with examples. */
  function sample(text: string): string {
    return expandCw(text, { mycall: mycall || "MYCALL", call: "DX1CALL", nr: "009", exch: "599 009", park: "AU 1961" }, config.cw);
  }

  function testCw(i: number) {
    const id = cwKeyId(tab, i);
    if (status.playing === id) return withSaved(() => api.keyerStop());
    return withSaved(() => api.keyerSendCw(id, sample(cwList[i].text)));
  }

  onMount(() => {
    api.serialPorts().then((p) => (ports = p)).catch(() => {});
    const unlisten = listen<KeyerStatus>(KEYER_STATUS_EVENT, (e) => {
      status = e.payload;
      if (e.payload.error) message = e.payload.error;
    });
    api
      .keyerInfo()
      .then((i) => {
        info = i;
        status = i.status;
      })
      .catch((e) => (message = errorText(e)));
    return () => {
      api.keyerStop().catch(() => {});
      unlisten.then((f) => f());
    };
  });

  let list = $derived(tab === "run" ? config.run : config.sp);
  let busy = $derived(!!status.playing || !!status.recording);

  /** Recording and testing use the settings as they are in this dialog. */
  async function withSaved(action: () => Promise<void>) {
    message = "";
    try {
      onsave($state.snapshot(config) as KeyerConfig);
      await action();
    } catch (e) {
      message = errorText(e);
    }
  }

  function record(i: number) {
    if (status.recording) return withSaved(() => api.keyerStop());
    const file = recordingName(tab, i);
    list[i].file = file;
    return withSaved(() => api.keyerRecord(file));
  }

  function test(i: number) {
    if (status.playing) return withSaved(() => api.keyerStop());
    return withSaved(() => api.keyerPlay(list[i].file));
  }

  async function choose(i: number) {
    const path = await open({
      title: `Message for ${tab === "run" ? "Run" : "S&P"} F${i + 1}`,
      filters: [{ name: "Sound", extensions: ["wav", "WAV"] }],
      multiple: false,
      directory: false,
    });
    if (path) list[i].file = path;
  }

  function fileName(f: string) {
    return f.split(/[\\/]/).pop() ?? f;
  }

  function isActive(i: number, what: string | null) {
    return !!what && !!list[i].file && what.endsWith(fileName(list[i].file));
  }

  // A park activation's CW: CQ POTA, the report, TU, and your park for a park-to-park contact. Asked twice, as it
  // replaces Run's messages.
  const POTA_CW: [string, string][] = [
    ["CQ POTA", "CQ POTA DE * * K"],
    ["Report", "! TU 5NN 5NN BK"],
    ["TU", "TU 72 DE * POTA"],
    ["My call", "*"],
    ["His call", "!"],
    ["Park", "P2P {PARK} {PARK}"],
    ["QRZ?", "QRZ POTA DE *"],
    ["Agn?", "AGN?"],
    ["Call?", "CALL?"],
    ["", ""],
    ["", ""],
    ["", ""],
  ];
  let potaArmed = $state(false);
  function loadPota() {
    if (!potaArmed) {
      potaArmed = true;
      setTimeout(() => (potaArmed = false), 4000);
      return;
    }
    potaArmed = false;
    config.cw.run = POTA_CW.map(([label, text]) => ({ label, text }));
    tab = "run";
  }
</script>

<!-- In a window of its own: Cancel and Save. On a tab of Settings, the window's own Save and Cancel do this. -->
{#snippet buttons()}
  <button onclick={onclose}>Cancel</button>
  <button
    class="primary"
    onclick={() => {
      onsave($state.snapshot(config) as KeyerConfig);
      onclose();
    }}>Save</button
  >
{/snippet}

<Modal title="Keyer" {onclose} wide {inline} footer={inline ? undefined : buttons}>
  <div class="form">
    <div class="tabs kinds" role="tablist">
      <button role="tab" aria-selected={kind === "voice"} class:on={kind === "voice"} onclick={() => (kind = "voice")}>Voice (phone)</button>
      <button role="tab" aria-selected={kind === "cw"} class:on={kind === "cw"} onclick={() => (kind = "cw")}>CW</button>
    </div>
    {#if kind === "cw"}
      <div class="row">
        <label>
          Send CW with
          <select bind:value={config.cw.method}>
            <option value="radio">The radio's own keyer (through Radio…)</option>
            <option value="winkeyer">A WinKeyer on a serial port</option>
          </select>
        </label>
        {#if config.cw.method === "winkeyer"}
          <label>
            WinKeyer port
            <select bind:value={config.cw.port}>
              <option value="">Choose…</option>
              {#each ports as p (p.path)}<option value={p.path}>{p.label}</option>{/each}
              {#if config.cw.port && !ports.some((p) => p.path === config.cw.port)}
                <option value={config.cw.port}>{config.cw.port} (not connected)</option>
              {/if}
            </select>
          </label>
        {/if}
        <label class="small">
          Speed
          <span><input type="number" min={CW_MIN_WPM} max={CW_MAX_WPM} step="1" bind:value={config.cw.wpm} /> wpm</span>
        </label>
        <label class="small" title="How a serial number's leading zeros are sent, as N1MM does: 009 as TT9, OO9, 009 or just 9">
          Leading zeros
          <select bind:value={config.cw.leading_zeros}>
            <option value="t">T (TT9)</option>
            <option value="o">O (OO9)</option>
            <option value="zero">0 (009)</option>
            <option value="drop">Left out (9)</option>
          </select>
        </label>
        <label class="small" title="The serial number's other digits as cut numbers: 1 A, 5 E, 7 G, 8 D, 9 N, 0 T. 599 is always 5NN.">
          Cut numbers
          <select bind:value={config.cw.cut_numbers}>
            <option value="none">None</option>
            <option value="zero_nine">0 and 9 (T, N)</option>
            <option value="all">All (A E G D N T)</option>
          </select>
        </label>
        <label class="small">
          CQ repeat pause
          <span
            ><input
              type="number"
              min="0.5"
              max="60"
              step="0.5"
              value={config.repeat_ms / 1000}
              onchange={(e) => (config.repeat_ms = Math.round(Number(e.currentTarget.value) * 1000) || config.repeat_ms)}
            /> s</span
          >
        </label>
      </div>
      <p class="hint">
        {#if config.cw.method === "winkeyer"}
          A K1EL WinKeyer (or a keyer that works like one) keys the radio itself. QSOXchange opens its port when the
          first message is sent and keeps it while QSOXchange is open.
        {:else if !radioConnected}
          No radio is connected yet: connect one under Radio…. The radio's own keyer sends the message: through Hamlib
          (most Icom, Kenwood, Yaesu and Elecraft radios), FLRig 1.4 or later with its CW keyer set up, TCI (the SDR's
          CW macros) or a FlexRadio (CWX). Turn on break-in (QSK or semi) on the radio.
        {:else}
          The radio's own keyer sends the message, so turn on break-in (QSK or semi) on the radio. If the radio can't
          send CW this way, the message line says so: use a WinKeyer instead.
        {/if}
      </p>
      <div class="tabs">
        <button class:on={tab === "run"} onclick={() => (tab = "run")}>Run</button>
        <button class:on={tab === "sp"} onclick={() => (tab = "sp")}>Search & Pounce</button>
        <button
          class="pota"
          class:arm={potaArmed}
          onclick={loadPota}
          title="Put the messages a park activation uses in Run: CQ POTA, the report, TU, your park for park-to-park ({'{PARK}'})"
          >{potaArmed ? "Replace Run's messages?" : "POTA messages"}</button
        >
      </div>
      <div class="keys">
        {#each cwList as m, i (i)}
          <div class="key cwkey">
            <span class="f">F{i + 1}</span>
            <input class="label" bind:value={m.label} placeholder="Label" maxlength="20" />
            <input class="mono" bind:value={m.text} placeholder="Message, e.g. TU *" spellcheck="false" autocomplete="off" title={m.text ? `Sent as: ${sample(m.text)}` : ""} />
            <button
              disabled={!m.text.trim() || (busy && status.playing !== cwKeyId(tab, i))}
              class:on={status.playing === cwKeyId(tab, i)}
              onclick={() => testCw(i)}
              title="Send it: this transmits">{status.playing === cwKeyId(tab, i) ? "■ Stop" : "▶ Send"}</button
            >
          </div>
        {/each}
      </div>
      <p class="hint">
        In messages, <code>*</code> is my call, <code>!</code> the call on the entry line, <code>#</code> the serial
        number and <code>{"{EXCH}"}</code> the exchange sent, as the entry line's Sent box shows it (599 goes out as 5NN).
        In a park log, <code>{"{PARK}"}</code> is your park (AU-1961 goes out as AU 1961).
        <code>{"{SEASON}"}</code> is the season's greeting: MERRY XMAS to Boxing Day, then HNY to 6 January, and
        nothing the rest of the year, so <code>TU {"{SEASON}"}</code> can stay on F3.
        F1 is CQ, as with voice; PgUp and PgDn change the speed in the log window. ▶ Send fills in DX1CALL and 001 for
        trying a message out.
      </p>
    {:else}
    <div class="row">
      <label>
        Sound output to the radio
        <select bind:value={config.output}>
          <option value="">System default</option>
          <!-- By place, not name: a phone can name two devices alike, and a list keyed by a repeated name stops the page. -->
          {#each info?.devices.outputs ?? [] as d, i (i)}<option value={d}>{d}</option>{/each}
          {#if config.output && info && !info.devices.outputs.includes(config.output)}
            <option value={config.output}>{config.output} (not connected)</option>
          {/if}
        </select>
      </label>
      <label>
        Microphone for recording
        <select bind:value={config.input}>
          <option value="">System default</option>
          {#each info?.devices.inputs ?? [] as d, i (i)}<option value={d}>{d}</option>{/each}
          {#if config.input && info && !info.devices.inputs.includes(config.input)}
            <option value={config.input}>{config.input} (not connected)</option>
          {/if}
        </select>
      </label>
    </div>
    <label class="level" title="How loud the messages go out, over TCI or the sound output: watch the radio's ALC. Recordings are saved at full level, so 0 dB suits most radios.">
      Message level
      <span>
        <input type="range" min="-12" max="12" step="1" value={config.level_db ?? 0} oninput={(e) => (config.level_db = Number(e.currentTarget.value))} />
        <b class="mono">{(config.level_db ?? 0) > 0 ? "+" : ""}{config.level_db ?? 0} dB</b>
        {#if (config.level_db ?? 0) !== 0}<button type="button" onclick={() => (config.level_db = 0)}>0 dB</button>{/if}
      </span>
    </label>
    <div class="row">
      <label class="check">
        <input type="checkbox" bind:checked={config.ptt} />
        Key the radio (PTT) through its connection
      </label>
      <label class="small">
        PTT delay
        <span><input type="number" min="0" max="1000" step="10" bind:value={config.ptt_delay_ms} /> ms</span>
      </label>
      <label class="small">
        CQ repeat pause
        <span
          ><input
            type="number"
            min="0.5"
            max="60"
            step="0.5"
            value={config.repeat_ms / 1000}
            onchange={(e) => (config.repeat_ms = Math.round(Number(e.currentTarget.value) * 1000) || config.repeat_ms)}
          /> s</span
        >
      </label>
    </div>
    <p class="hint">
      {#if config.ptt && tci && radioConnected}
        The radio is connected by TCI, so messages are sent over TCI as the transmit audio and the sound output
        isn't used. Esc stops at once. With AetherSDR, turn its TCI server on and DAX on, with the DAX TX stream
        Selected.
      {:else if config.ptt && !radioConnected}
        No radio is connected, so PTT can't be sent: the radio's VOX will have to key it.
      {:else if config.ptt}
        QSOXchange keys the radio, waits the PTT delay, plays the message on the sound output and unkeys. Esc stops
        at once. For a FlexRadio with AetherSDR, connect by TCI under Radio… instead: AetherSDR only takes voice
        messages that way.
      {:else}
        QSOXchange only plays the message; the radio's VOX keys it.
      {/if}
    </p>

    <div class="tabs">
      <button class:on={tab === "run"} onclick={() => (tab = "run")}>Run</button>
      <button class:on={tab === "sp"} onclick={() => (tab = "sp")}>Search & Pounce</button>
    </div>
    <div class="keys">
      {#each list as m, i (i)}
        <div class="key">
          <span class="f">F{i + 1}</span>
          <input class="label" bind:value={m.label} placeholder="Label" maxlength="20" />
          <span class="file" title={m.file}>{m.file ? fileName(m.file) : "not recorded"}</span>
          <button
            class="rec"
            class:on={isActive(i, status.recording)}
            disabled={busy && !isActive(i, status.recording)}
            onclick={() => record(i)}
            title="Record from the microphone (Ctrl+Shift+F{i + 1} in the log window)"
            >{isActive(i, status.recording) ? "■ Stop" : "● Record"}</button
          >
          <button
            disabled={!m.file || (busy && !isActive(i, status.playing))}
            class:on={isActive(i, status.playing)}
            onclick={() => test(i)}
            title="Play it to the radio: this transmits">{isActive(i, status.playing) ? "■ Stop" : "▶ Play"}</button
          >
          <button onclick={() => choose(i)} disabled={busy} title="Use an existing .wav file">File…</button>
        </div>
      {/each}
    </div>
    <p class="hint">
      Recordings are saved in {info?.voice_dir ?? "the voice folder"}. F1 is the CQ key: it switches to Run, and
      CQ repeat sends it again after the pause. Shift+F-key plays the other set's key.
    </p>
    {#if status.recording}<p class="recording">● Recording <LevelMeter /></p>{/if}
    {/if}
    {#if message}<p class="error">{message}</p>{/if}
  </div>

</Modal>

<style>

  .form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row {
    display: flex;
    gap: 12px;
    align-items: end;
    flex-wrap: wrap;
  }
  .row > label {
    flex: 1;
    min-width: 14em;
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
  label.level span {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  label.level input[type="range"] {
    flex: 1;
    max-width: 320px;
  }
  label.small {
    flex: 0 0 auto;
    min-width: 0;
  }
  label.small input {
    width: 5em;
  }
  .hint {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .tabs .pota {
    margin-left: auto;
  }
  .tabs .pota.arm {
    border-color: var(--bad);
    color: var(--bad);
  }
  .tabs {
    display: flex;
    gap: 4px;
  }
  .tabs .on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--bg);
  }
  .keys {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .key {
    display: grid;
    grid-template-columns: 2.6em 10em 1fr auto auto auto;
    gap: 6px;
    align-items: center;
  }
  .key.cwkey {
    grid-template-columns: 2.6em 10em 1fr auto;
  }
  .kinds {
    margin-bottom: 2px;
  }
  code {
    font-family: var(--mono, monospace);
    color: var(--fg);
  }
  .key .f {
    font-weight: 700;
    color: var(--muted);
  }
  .key .file {
    font-size: 0.82rem;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .key button {
    font-size: 0.8rem;
    padding: 3px 8px;
  }
  .recording {
    margin: 0;
    color: var(--bad);
    font-weight: 600;
  }
  .rec.on,
  button.on {
    background: var(--bad);
    border-color: var(--bad);
    color: var(--bg);
  }
  /* A phone: a CW key's message on a line of its own under its label, so neither runs off the edge. */
  @media (max-width: 700px) {
    .key input {
      min-width: 0;
    }
    .key.cwkey {
      grid-template-columns: 2.6em minmax(0, 1fr) auto;
    }
    .key.cwkey input.mono {
      grid-column: 2 / -1;
      grid-row: 2;
    }
    .key {
      grid-template-columns: 2.6em minmax(0, 1fr) auto auto auto;
    }
    .row > label {
      min-width: 0;
    }
  }
</style>
