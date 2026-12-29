<script lang="ts">
  import { untrack } from "svelte";
  import Brand from "./Brand.svelte";
  import { errorText, formatFreq, isLocator, type RigConfig, type RigStatus } from "$lib/api";
  import { onBack } from "$lib/backstack";
  import { locate } from "$lib/location";
  import { isMobile } from "$lib/platform";
  import { radioName } from "$lib/radioname";

  /** A phone's opening screen while no log is open (a new phone, or the open log deleted): start an activation, log
   * from home, open a log, or pair with the main logger. The radio's connection is shown at the top. */
  let {
    callsign = "",
    locator = "",
    pairedWith = "",
    radio,
    status,
    notice = "",
    noticeIsError = false,
    onactivate,
    oneveryday,
    onopen,
    onpair,
    onconnect,
    onradio,
    onsettings,
  }: {
    /** Your call and grid from the settings, for an everyday log. */
    callsign?: string;
    locator?: string;
    /** The main logger this phone is paired with, if it is. */
    pairedWith?: string;
    /** The radio in the settings, and how its connection is. */
    radio: RigConfig;
    status: RigStatus;
    notice?: string;
    noticeIsError?: boolean;
    onactivate: () => void;
    /** Open the everyday log, or make one. */
    oneveryday: (call: string, grid: string) => Promise<void>;
    onopen: () => Promise<void>;
    onpair: () => Promise<void>;
    /** Connect to the radio in the settings, now. */
    onconnect: () => Promise<void>;
    /** Settings › Radio. */
    onradio: () => void;
    onsettings: () => void;
  } = $props();

  let busy = $state(false);
  let error = $state("");
  async function act(f: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await f();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  // An everyday log needs a call and a grid: asked for once, on a page of their own, when the settings have none.
  let asking = $state(false);
  let call = $state("");
  let grid = $state("");
  let locating = $state(false);
  $effect(() => {
    if (asking) return onBack(() => (asking = false));
  });

  function everyday() {
    if (callsign.trim() && isLocator(locator)) return act(() => oneveryday(callsign, locator));
    error = "";
    call = callsign.toUpperCase();
    grid = locator;
    asking = true;
    if (!grid) findMe();
  }
  async function findMe() {
    locating = true;
    try {
      const here = await locate();
      if (here && !untrack(() => grid.trim())) grid = here.locator;
    } catch {
      // No fix: the grid is typed.
    } finally {
      locating = false;
    }
  }
  function startEveryday() {
    if (!call.trim()) return (error = "Enter your callsign.");
    if (!isLocator(grid)) return (error = "Enter your grid locator, like QF56od.");
    act(() => oneveryday(call.trim().toUpperCase(), grid.trim()));
  }

  const radioOn = $derived(radio.kind !== "none");
</script>

<div class="home" class:mobile={isMobile}>
  <header>
    {#if asking}
      <button class="icon" onclick={() => ((asking = false), (error = ""))} aria-label="Back">‹</button>
      <h1>Everyday log</h1>
    {:else}
      <h1><Brand size={26} /></h1>
      <button class="icon settings" onclick={onsettings} aria-label="Settings" title="Settings">⚙</button>
    {/if}
  </header>

  <div class="body">
    {#if asking}
      <p class="muted">For logging from home, hunting and DX. Your call and grid are kept for next time.</p>
      <label>
        <span>Your call</span>
        <input class="mono" value={call} oninput={(e) => (call = e.currentTarget.value.toUpperCase())} autocapitalize="characters" autocomplete="off" spellcheck="false" placeholder="VK2ABC" />
      </label>
      <label>
        <span>Grid{locating ? " (finding you…)" : ""}</span>
        <input class="mono" bind:value={grid} autocomplete="off" spellcheck="false" placeholder="QF56od" />
      </label>
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <button class="go" onclick={startEveryday} disabled={busy}>{busy ? "Starting…" : "Start logging"}</button>
    {:else}
      {#if radioOn}
        <section class="radio" aria-label="Radio">
          <span class="led" class:on={status.connected} class:off={!!status.error && !status.connected}></span>
          <div class="what" role="status">
            <b>{radioName(radio)}</b>
            {#if status.connected}
              <span class="mono">{status.freq_hz != null ? `${formatFreq(status.freq_hz)} kHz ${status.rig_mode ?? ""}` : "Connected"}</span>
            {:else if status.error}
              <span class="bad">Not connected: {status.error}</span>
            {:else}
              <span class="muted">Connecting…</span>
            {/if}
          </div>
          <div class="buttons">
            {#if !status.connected && status.error}
              <button class="small" onclick={() => act(onconnect)} disabled={busy}>Connect</button>
            {/if}
            <button class="small" onclick={onradio}>{status.connected ? "Change" : "Set up"}</button>
          </div>
        </section>
      {/if}

      <button class="choice first" onclick={onactivate} disabled={busy}>
        <b>Start an activation</b><span>At a park, a silo or on a summit</span>
      </button>
      <button class="choice" onclick={everyday} disabled={busy}>
        <b>Everyday log</b><span>From home: hunting, chasing and DX</span>
      </button>
      <button class="choice" onclick={() => act(onopen)} disabled={busy}>
        <b>Open a log</b><span>One you have, a contest, or a file to import</span>
      </button>
      <button class="choice" onclick={() => act(onpair)} disabled={busy}>
        {#if pairedWith}
          <b>Paired with {pairedWith}</b><span>Your logs are sent there from the log's menu</span>
        {:else}
          <b>Pair with your main logger</b><span>To send your contacts to the computer at home</span>
        {/if}
      </button>
      {#if !radioOn}<button class="ghost" onclick={onradio}>Connect a radio…</button>{/if}
      {#if error}
        <p class="bad" role="alert">{error}</p>
      {:else if notice}
        <p class={noticeIsError ? "bad" : "muted"} role="status">{notice}</p>
      {/if}
    {/if}
  </div>
</div>

<style>
  .home {
    position: fixed;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--fg);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
  }
  .home.mobile {
    padding-top: max(env(safe-area-inset-top), 28px);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 10px 16px;
    background: var(--panel);
    border-bottom: 2px solid var(--accent);
  }
  h1 {
    margin: 0;
    font-size: 1.2rem;
    color: var(--accent);
  }
  .icon {
    min-width: 44px;
    min-height: 44px;
    font-size: 1.8rem;
    background: transparent;
    box-shadow: none;
    border: none;
    color: var(--fg);
  }
  .settings {
    margin-left: auto;
    font-size: 1.4rem;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
    box-sizing: border-box;
  }
  p {
    margin: 0;
  }
  .mono {
    font-family: ui-monospace, "SF Mono", "Roboto Mono", Menlo, monospace;
  }
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--bad);
  }
  .radio {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .led {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--warn);
  }
  .led.on {
    background: var(--ok);
  }
  .led.off {
    background: var(--bad);
  }
  .what {
    flex: 1 1 200px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }
  .what span {
    font-size: 0.85rem;
  }
  .buttons {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  .small {
    flex: none;
    min-height: 44px;
    padding: 0 12px;
    border-radius: 8px;
  }
  .choice {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 4px;
    min-height: 76px;
    padding: 12px 16px;
    border-radius: 10px;
    background: var(--panel);
    border: 1px solid var(--border);
    color: var(--fg);
    text-align: left;
  }
  .choice b {
    font-size: 1.15rem;
  }
  .choice span {
    font-size: 0.9rem;
    font-weight: 400;
    color: var(--muted);
  }
  .choice.first {
    background: var(--primary);
    border-color: var(--primary-border);
    color: var(--primary-fg);
  }
  .choice.first span {
    color: inherit;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.75rem;
    color: var(--label);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  label input {
    font-size: 1.1rem;
    padding: 10px;
    min-height: 48px;
    width: 100%;
    box-sizing: border-box;
    border-radius: 8px;
  }
  .go {
    flex: none;
    min-height: 56px;
    font-size: 1.15rem;
    font-weight: 800;
    background: var(--primary);
    border: 1px solid var(--primary-border);
    color: var(--primary-fg);
    border-radius: 10px;
  }
  .ghost {
    flex: none;
    min-height: 44px;
    background: transparent;
    box-shadow: none;
    border: none;
    color: var(--muted);
    text-decoration: underline;
  }
</style>
