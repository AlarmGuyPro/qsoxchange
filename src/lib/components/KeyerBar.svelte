<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    api,
    cwKeyId,
    errorText,
    expandCw,
    recordingName,
    CW_MAX_WPM,
    CW_MIN_WPM,
    KEYER_STATUS_EVENT,
    type CwMacros,
    type KeyerConfig,
    type KeyerStatus,
    type KeySet,
  } from "$lib/api";

  let {
    config,
    phone,
    cw = false,
    macros,
    call,
    freqHz = null,
    onchange,
    onsettings,
    tools,
    activity = $bindable(null),
    keySet = $bindable(null),
    esm = null,
    onsent,
  }: {
    config: KeyerConfig;
    /** Voice messages only play in phone modes. */
    phone: boolean;
    /** In CW the F-keys send the CW messages instead. */
    cw?: boolean;
    /** What the CW macros stand for. */
    macros: CwMacros;
    /** The call being typed: typing one stops CQ repeat, as in N1MM. */
    call: string;
    /** The radio's frequency, when it's connected: tuning away from the run
     * frequency switches to S&P, as in N1MM. */
    freqHz?: number | null;
    /** Save a change to the keyer settings (a new recording, the repeat time). */
    onchange: (config: KeyerConfig) => void;
    /** Open the voice keyer settings: a right-click on an F-key. */
    onsettings?: () => void;
    /** More buttons at the end of the row (the entry line's Stop, Wipe and the rest). */
    tools?: Snippet;
    /** What the keyer is doing, for the entry line's status line to show: none when it's idle. */
    activity?: { kind: "rec" | "tx" | "repeat" | "note"; text: string } | null;
    /** Run or S&P, as the keyer has it now, for the entry line to log with. */
    keySet?: KeySet | null;
    /** ESM: the keys Enter sends next, lit on the bar (none when ESM is off). */
    esm?: { set: KeySet; keys: number[] } | null;
    /** A message key went out (by its F-key, a click or ESM), for the entry line to know the exchange has gone. */
    onsent?: (set: KeySet, key: number) => void;
  } = $props();

  /** ESM in the mode the bar is in: CW and phone are switched on and off apart, as in N1MM+. */
  let esmOn = $derived(cw ? !!config.esm_cw : phone ? !!config.esm_phone : false);
  /** Ctrl+M and the ESM button. */
  function toggleEsm() {
    if (!cw && !phone) {
      note = "ESM sends the F-key messages, in CW and phone";
      return;
    }
    const key = cw ? "esm_cw" : "esm_phone";
    onchange({ ...config, [key]: !config[key] });
    note = `ESM ${config[key] ? "off" : "on"} in ${cw ? "CW" : "phone"}: Enter ${config[key] ? "logs" : "sends the next message"}`;
  }

  /** The last message key sent, for = to send again (N1MM+). */
  let lastSent: { which: KeySet; key: number } | null = null;

  /** = : the last message again. */
  export async function repeatLast() {
    if (!lastSent) {
      note = "Nothing sent yet to repeat";
      return;
    }
    await sendKeys(lastSent.which, [lastSent.key]);
  }

  /** Voice messages waiting their turn (ESM's F5 + F2 on phone): a voice message stops the one playing, so the next
   * starts when the last says it's finished. */
  let pendingVoice: { which: KeySet; key: number }[] = [];

  /** Send `keys` one after another, as ESM does: CW queues them itself; on phone, those not recorded are passed over
   * (you say them). `callFirst` puts the call before the first, in CW: a corrected call with the TU. */
  export async function sendKeys(which: KeySet, keys: number[], callFirst = false) {
    if (keys[0] === 0) set = "run";
    if (repeat && !(which === "run" && keys.length === 1 && keys[0] === 0)) stopRepeat();
    if (cw) {
      for (const [i, key] of keys.entries()) await sendCw(which, key, i === 0 && callFirst);
      if (!keys.length && callFirst) await sendText(untrack(() => macros.call));
      return;
    }
    if (!phone) return;
    const list = which === "run" ? config.run : config.sp;
    const ready = keys.filter((k) => list[k]?.file);
    pendingVoice = ready.slice(1).map((key) => ({ which, key }));
    if (ready.length) await playVoice(which, ready[0]);
  }

  let set = $state<KeySet>("run");
  $effect(() => {
    keySet = set;
  });
  /** Where Run was chosen (the Run button or Alt+U): the CQ frequency. F1 doesn't
   * move it, so sending CQ on a spot you're pouncing on can't change what Run means. */
  let runHz: number | null = null;
  /** Tuning more than this far from the CQ frequency means searching and pouncing. */
  const RUN_TOLERANCE_HZ = 200;

  /** Run mode at the frequency you're on now: the Run button and Alt+U. */
  function goRun() {
    set = "run";
    runHz = untrack(() => freqHz);
  }

  // As in N1MM: tuning away from the CQ frequency switches to S&P (stopping
  // CQ repeat), and tuning back to it switches back to Run.
  $effect(() => {
    const hz = freqHz;
    if (hz == null || runHz == null) return;
    const away = Math.abs(hz - runHz) > RUN_TOLERANCE_HZ;
    untrack(() => {
      if (away && set === "run") {
        set = "sp";
        if (repeat) stopRepeat();
      } else if (!away && set === "sp") {
        set = "run";
      }
    });
  });
  let repeat = $state(false);
  let status = $state<KeyerStatus>({ playing: null, recording: null, finished: null, error: null });
  let note = $state("");
  let repeatInput: HTMLInputElement | undefined = $state();
  /** The next CQ when repeating, and when it's due. */
  let repeatTimer: ReturnType<typeof setTimeout> | undefined;
  let nextCq = $state<number | null>(null);

  let busy = $derived(!!status.playing || !!status.recording);
  /** The keys of a set as the bar shows them: the CW messages in CW, else the recordings. */
  function keysOf(which: KeySet) {
    if (cw) {
      return (which === "run" ? config.cw.run : config.cw.sp).map((m, i) => ({
        label: m.label,
        ready: !!m.text.trim(),
        id: cwKeyId(which, i),
      }));
    }
    return (which === "run" ? config.run : config.sp).map((m) => ({ label: m.label, ready: !!m.file, id: m.file }));
  }
  let messages = $derived(keysOf(set));
  /** What the status calls the CQ key while it plays: CQ repeat waits for it to finish. */
  let cqFile = $derived(keysOf("run")[0]?.id ?? "");
  let active = $derived(phone || cw);
  // What the keyer is doing, handed to the entry line's status line.
  $effect(() => {
    activity = status.recording
      ? { kind: "rec", text: `● Recording ${set === "run" ? "Run" : "S&P"} key: press Ctrl+Shift+F-key or Esc to stop` }
      : status.playing
        ? { kind: "tx", text: `${cw ? "sending" : "playing"} ${playingLabel} · Esc stops` }
        : repeat
          ? { kind: "repeat", text: `${nextCq ? "CQ again shortly" : "CQ repeat on: F1 to start"} · Esc or typing a call stops it` }
          : note
            ? { kind: "note", text: note }
            : null;
  });

  let playingLabel = $derived.by(() => {
    const p = status.playing;
    if (!p) return "";
    const key = [...keysOf("run"), ...keysOf("sp")].find((k) => k.id && p.endsWith(k.id));
    return key?.label || p.split(/[\\/]/).pop() || "";
  });

  onMount(() => {
    const unlisten = listen<KeyerStatus>(KEYER_STATUS_EVENT, (e) => {
      status = e.payload;
      if (e.payload.error) {
        note = e.payload.error;
        stopRepeat();
      }
      // ESM's next voice message, once the last one has finished.
      if (e.payload.finished && pendingVoice.length) {
        const next = pendingVoice.shift()!;
        playVoice(next.which, next.key);
      }
      // The CQ ended by itself: send it again after the pause.
      if (repeat && e.payload.finished && e.payload.finished.endsWith(cqFile) && cqFile) {
        clearTimeout(repeatTimer);
        nextCq = Date.now() + config.repeat_ms;
        repeatTimer = setTimeout(() => {
          nextCq = null;
          if (repeat && !untrack(() => call).trim()) play("run", 0);
        }, config.repeat_ms);
      }
    });
    api.keyerInfo().then((i) => (status = i.status)).catch(() => {});
    return () => {
      clearTimeout(repeatTimer);
      unlisten.then((f) => f());
      api.keyerStop().catch(() => {});
    };
  });

  function stopRepeat() {
    repeat = false;
    nextCq = null;
    clearTimeout(repeatTimer);
  }

  // Starting to type a callsign stops CQ repeat.
  $effect(() => {
    if (call.trim()) untrack(() => repeat && stopRepeat());
  });

  async function play(which: KeySet, key: number) {
    // Another message ends CQ repeat, as in N1MM+: the CQ going out finishes, and this one follows it, not another CQ.
    if (repeat && !(which === "run" && key === 0)) stopRepeat();
    if (cw) return sendCw(which, key);
    if (!phone) {
      note = "The F-keys send in phone modes (recordings) and CW (typed messages)";
      return;
    }
    pendingVoice = [];
    await playVoice(which, key);
  }

  async function playVoice(which: KeySet, key: number) {
    const msg = (which === "run" ? config.run : config.sp)[key];
    note = "";
    try {
      await api.keyerPlay(msg?.file ?? "");
      lastSent = { which, key };
      onsent?.(which, key);
    } catch (e) {
      note = errorText(e);
    }
  }

  async function sendCw(which: KeySet, key: number, callFirst = false) {
    const msg = (which === "run" ? config.cw.run : config.cw.sp)[key];
    if (!msg?.text.trim()) {
      // ESM passes over a key with no message (F8 left empty, say) rather than stopping.
      if (!callFirst) note = `F${key + 1} has no CW message: type one on the Keyer tab of Settings`;
      else await sendText(untrack(() => macros.call));
      return;
    }
    note = "";
    const m = untrack(() => macros);
    try {
      await api.keyerSendCw(cwKeyId(which, key), (callFirst ? `${m.call} ` : "") + expandCw(msg.text, m, config.cw));
      lastSent = { which, key };
      onsent?.(which, key);
    } catch (e) {
      note = errorText(e);
    }
  }

  /** Some CW of its own, not a key's message (a corrected call). */
  async function sendText(text: string) {
    if (!text.trim()) return;
    try {
      await api.keyerSendCw("cw-text", text);
    } catch (e) {
      note = errorText(e);
    }
  }

  /** PgUp and PgDn: CW two words a minute faster or slower, as in N1MM. */
  function changeSpeed(by: number) {
    const wpm = Math.min(CW_MAX_WPM, Math.max(CW_MIN_WPM, config.cw.wpm + by));
    if (wpm !== config.cw.wpm) onchange({ ...config, cw: { ...config.cw, wpm } });
  }

  function setWpm(text: string) {
    const wpm = Math.round(Number(text));
    if (wpm >= CW_MIN_WPM && wpm <= CW_MAX_WPM) onchange({ ...config, cw: { ...config.cw, wpm } });
  }

  async function record(key: number) {
    if (cw) {
      note = "CW messages are typed, not recorded: change them on the Keyer tab of Settings";
      return;
    }
    try {
      if (status.recording) {
        await api.keyerStop();
        return;
      }
      const file = recordingName(set, key);
      const list = (set === "run" ? config.run : config.sp).map((m, i) => (i === key ? { ...m, file } : m));
      onchange({ ...config, [set]: list });
      note = "";
      await api.keyerRecord(file);
    } catch (e) {
      note = errorText(e);
    }
  }

  async function stopAll() {
    stopRepeat();
    pendingVoice = [];
    try {
      await api.keyerStop();
    } catch (e) {
      note = errorText(e);
    }
  }

  function setRepeatSeconds(text: string) {
    const s = Number(text);
    if (s > 0 && s <= 60) onchange({ ...config, repeat_ms: Math.round(s * 1000) });
  }

  /** Function keys work anywhere in the window except in a dialog. */
  function onkeydown(e: KeyboardEvent) {
    const fkey = /^F([1-9]|1[0-2])$/.exec(e.key);
    if (fkey) {
      // Keep the browser's own F-keys (F5 reload, F7 caret browsing) out of the way.
      e.preventDefault();
      if (document.querySelector("[role=dialog]")) return;
      const key = Number(fkey[1]) - 1;
      if ((e.ctrlKey || e.metaKey) && e.shiftKey) record(key);
      else if (e.shiftKey) play(set === "run" ? "sp" : "run", key);
      else if (key === 0) {
        // F1 is CQ: it always switches to Run, but leaves the run frequency where it was.
        set = "run";
        play("run", 0);
      } else play(set, key);
      return;
    }
    if (document.querySelector("[role=dialog]")) return;
    if (cw && (e.key === "PageUp" || e.key === "PageDown") && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      changeSpeed(e.key === "PageUp" ? 2 : -2);
      return;
    }
    if (e.key === "Escape" && (busy || repeat)) {
      // Stop transmitting; what is typed on the entry line stays (Alt+W wipes it).
      e.preventDefault();
      e.stopPropagation();
      stopAll();
    } else if (e.altKey && e.code === "KeyR") {
      e.preventDefault();
      if (repeat) stopRepeat();
      else repeat = true;
    } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyR") {
      e.preventDefault();
      repeatInput?.focus();
      repeatInput?.select();
    } else if (e.ctrlKey && !e.altKey && !e.metaKey && e.code === "KeyM") {
      // Ctrl+M, as in N1MM+ (Ctrl, not ⌘, on a Mac too: ⌘M minimises the window).
      e.preventDefault();
      toggleEsm();
    } else if (e.altKey && e.code === "KeyU") {
      e.preventDefault();
      if (set === "run") set = "sp";
      else goRun();
    }
  }

  function label(i: number) {
    return messages[i]?.label || "";
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="bar" class:off={!active}>
  <div class="sets" role="radiogroup" aria-label="Operating mode" title="Run or Search & Pounce messages (Alt+U)">
    <button class="set" class:on={set === "run"} role="radio" aria-checked={set === "run"} onclick={goRun} tabindex="-1"
      >Run</button
    >
    <button class="set sp" class:on={set === "sp"} role="radio" aria-checked={set === "sp"} onclick={() => (set = "sp")} tabindex="-1"
      >S&amp;P</button
    >
  </div>
  <div class="keys" class:sp={set === "sp"}>
    {#each messages as m, i (i)}
      <button
        class="key"
        class:playing={!!status.playing && m.ready && status.playing.endsWith(m.id)}
        class:recording={!cw && !!status.recording && status.recording.endsWith(recordingName(set, i))}
        class:empty={!m.ready}
        class:esm={!!esm && esm.set === set && esm.keys.includes(i)}
        onclick={() => (i === 0 ? ((set = "run"), play("run", 0)) : play(set, i))}
        oncontextmenu={(e) => {
          if (!onsettings) return;
          e.preventDefault();
          onsettings();
        }}
        title="{(cw
          ? m.ready
            ? `Send: ${expandCw((set === 'run' ? config.cw.run : config.cw.sp)[i].text, macros, config.cw)}`
            : 'No CW message: type one on the Keyer tab of Settings'
          : m.ready
            ? `Play ${m.id}`
            : 'Not recorded: Ctrl+Shift+F' + (i + 1) + ' records it') + ' · right-click for the keyer settings'}"
        tabindex="-1"
      >
        <span class="f">F{i + 1}</span>
        <span class="label">{label(i)}</span>
      </button>
    {/each}
  </div>
  <button
    class="esmbtn"
    class:on={esmOn}
    onclick={toggleEsm}
    title="ESM, Enter sends messages (Ctrl+M), as in N1MM+: Enter sends the message the contact needs next, lit on its key, and logs at the end. On or off in CW and phone apart."
    tabindex="-1">ESM</button
  >
  <button
    class="repeat"
    class:on={repeat}
    onclick={() => (repeat ? stopRepeat() : (repeat = true))}
    title="CQ repeat: F1 again after the pause, until you type a call or press Esc (Alt+R)"
    tabindex="-1">⟳ CQ</button
  >
  <label class="every" title="Pause between CQs (Ctrl+R)">
    <input
      bind:this={repeatInput}
      type="number"
      min="0.5"
      max="60"
      step="0.5"
      value={config.repeat_ms / 1000}
      onchange={(e) => setRepeatSeconds(e.currentTarget.value)}
      onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />s
  </label>
  {#if cw}
    <label class="every wpm" title="CW speed in words per minute (PgUp faster, PgDn slower)">
      <input
        type="number"
        min={CW_MIN_WPM}
        max={CW_MAX_WPM}
        step="1"
        value={config.cw.wpm}
        onchange={(e) => setWpm(e.currentTarget.value)}
        onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />wpm
    </label>
  {/if}
  {#if tools}<div class="tools">{@render tools()}</div>{/if}
</div>

<style>
  /* Everything in one row, as in N1MM's compact layout: Run and S&P, the twelve F-keys, CQ repeat, then the tools.
     On a narrow window the keys fold into two rows of six. */
  .bar {
    container-type: inline-size;
    display: flex;
    gap: 5px;
    align-items: stretch;
  }
  .sets {
    flex: none;
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .bar.off .keys {
    opacity: 0.55;
  }
  .keys {
    flex: 1 1 auto;
    min-width: 0;
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    gap: 4px;
  }
  @container (max-width: 1100px) {
    .keys {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
  }
  .tools {
    flex: none;
    display: flex;
    gap: 4px;
    align-items: center;
    margin-left: 4px;
    padding-left: 8px;
    border-left: 1px solid var(--border);
  }
  button {
    font-size: 0.78rem;
    padding: 3px 4px;
  }
  .key {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    line-height: 1.2;
    padding: 4px 6px;
  }
  .key .f {
    font-size: 0.68rem;
    color: var(--muted);
    font-weight: 700;
  }
  .key .label {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Coloured pills: Run blue, S&P green. Empty keys are a softer shade; a key that's playing glows. */
  .keys {
    --key: var(--accent);
  }
  .keys.sp {
    --key: var(--ok);
  }
  .key {
    border-radius: 10px;
    background: color-mix(in srgb, var(--key) 24%, var(--panel));
    border: 1px solid color-mix(in srgb, var(--key) 60%, var(--border));
    transition:
      background 0.15s,
      box-shadow 0.15s;
  }
  .key:hover {
    background: color-mix(in srgb, var(--key) 36%, var(--panel));
  }
  .key .f {
    color: var(--key);
  }
  .key .label {
    font-weight: 600;
  }
  .key.empty {
    background: color-mix(in srgb, var(--key) 9%, var(--panel));
    border-color: color-mix(in srgb, var(--key) 30%, var(--border));
  }
  .key.empty .label {
    color: var(--muted);
    font-weight: 400;
  }
  .key.playing {
    --key: var(--bad);
    background: color-mix(in srgb, var(--bad) 35%, var(--panel));
    border-color: var(--bad);
    animation: glow 1.2s ease-in-out infinite;
  }
  /* What Enter sends next, in ESM: lit blue, as N1MM+'s buttons are. */
  .key.esm {
    --key: var(--cfm);
    background: color-mix(in srgb, var(--cfm) 30%, var(--panel));
    border-color: var(--cfm);
    box-shadow: 0 0 8px 1px color-mix(in srgb, var(--cfm) 55%, transparent);
  }
  .key.recording {
    --key: var(--bad);
    border-color: var(--bad);
    animation: glow 0.8s ease-in-out infinite;
  }
  @keyframes glow {
    0%,
    100% {
      box-shadow: 0 0 4px 1px color-mix(in srgb, var(--key) 55%, transparent);
    }
    50% {
      box-shadow: 0 0 14px 4px color-mix(in srgb, var(--key) 85%, transparent);
    }
  }
  .set {
    flex: 0 0 auto;
    min-width: 3.6em;
    padding: 3px 10px;
    font-weight: 700;
    border-radius: 10px;
    --key: var(--accent);
  }
  .set.sp {
    --key: var(--ok);
  }
  .set.on {
    background: color-mix(in srgb, var(--key) 30%, var(--panel));
    border-color: var(--key);
    color: var(--fg);
    box-shadow: 0 0 10px 2px color-mix(in srgb, var(--key) 60%, transparent);
  }
  .esmbtn {
    flex: none;
    align-self: center;
    border-radius: 10px;
    font-weight: 700;
    color: var(--muted);
  }
  .esmbtn.on {
    color: var(--fg);
    background: color-mix(in srgb, var(--cfm) 28%, var(--panel));
    border-color: var(--cfm);
  }
  .repeat {
    flex: none;
    align-self: center;
    border-radius: 10px;
    white-space: nowrap;
  }
  .repeat.on {
    background: color-mix(in srgb, var(--warn) 28%, var(--panel));
    border-color: var(--warn);
    --key: var(--warn);
    animation: glow 1.6s ease-in-out infinite;
  }
  .every {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .every input {
    width: 3.6em;
    padding: 2px 4px;
    font-size: 0.78rem;
  }
</style>
