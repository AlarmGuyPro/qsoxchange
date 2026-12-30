<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { bandOfKhz, parseFreqKhz } from "$lib/bands";
  import { api, errorText, generalMode, type LogView } from "$lib/api";
  import { isAusParks, isSiota, isWwbota, isWwff, isZlota, parkRefs } from "$lib/exchange";

  /** Spotting yourself from a park log: POTA parks to POTA, WWFF references and silos to ParksnPeaks,
   * bunkers to WWBOTA. Needs the internet (a
   * phone hotspot). In the Park activation panel, and offered when a park log is started. */
  let {
    view,
    radioKhz = null,
    radioMode = null,
    only,
    closeLabel = "Close",
    focus = false,
    onspotted,
    onclose,
  }: {
    view: LogView;
    /** The radio's frequency, when it's connected: what the spot says. */
    radioKhz?: number | null;
    /** The radio's own mode (USB, CW…), when it's connected. */
    radioMode?: string | null;
    /** The references whose service can be reached, when that's been checked: the others start unticked. */
    only?: string[];
    closeLabel?: string;
    /** Start in the frequency box: in a window of its own, so typing doesn't go to the entry line behind it. */
    focus?: boolean;
    /** At least one spot went out. */
    onspotted?: () => void;
    onclose: () => void;
  } = $props();

  let mine = $derived(parkRefs(view.setup.sent_number));
  /** The references that can be spotted from here: AUSParks takes spots only on its own website. */
  let spottable = $derived(mine.filter((p) => !isAusParks(p)));

  // What to start from: the radio, else the last contact.
  const last = untrack(() => view.qsos.at(-1));
  const usual = last?.mode ?? "SSB";
  /** In MHz, as it's said on the air: 14.220, or 14.0745 when it's between. */
  const mhz = (khz: number) => (khz / 1000).toFixed(4).replace(/0$/, "");
  function modeOfRadio(): string | null {
    const m = radioMode ? generalMode(radioMode, usual) : null;
    return m && view.contest.modes.includes(m) ? m : null;
  }
  const start = untrack(() => {
    const khz = radioKhz ?? last?.freq_khz ?? null;
    return {
      freq: khz ? mhz(khz) : "",
      mode: modeOfRadio() ?? usual,
      pick: Object.fromEntries(spottable.map((p) => [p, !only || only.includes(p)])),
    };
  });
  let freqBox = $state<HTMLInputElement>();
  // Not autofocus: a page honours that only once, and this window can open for each new log.
  onMount(() => {
    if (focus) freqBox?.focus();
  });
  let freq = $state(start.freq);
  let mode = $state(start.mode);
  /** Changed by hand: the radio no longer fills it in. */
  let freqTyped = $state(false);
  let modeChosen = $state(false);
  // The radio, while this is open: it may connect, or be tuned, after the window opens.
  $effect(() => {
    if (radioKhz != null && !freqTyped) freq = mhz(radioKhz);
  });
  $effect(() => {
    const m = modeOfRadio();
    if (m && !modeChosen) mode = m;
  });
  let khz = $derived(parseFreqKhz(freq));
  /** On no band: a slip, which mustn't go to the hunters or the radio. */
  let offBand = $derived(freq.trim() !== "" && (khz == null || bandOfKhz(khz) == null));
  /** What the radio did, when it was sent to the spot's frequency. */
  let tuned = $state<{ ok: boolean; text: string } | null>(null);

  /** The radio to where the spot says you are, if it's somewhere else. */
  async function tuneRadio(khz: number) {
    tuned = null;
    if (radioKhz == null || (Math.abs(radioKhz - khz) < 0.05 && (!modeChosen || modeOfRadio() === mode))) return;
    const what = `${mhz(khz)} MHz, ${mode}`;
    try {
      const went = await api.rigTune(khz * 1000, mode);
      tuned = went ? { ok: true, text: `Radio on ${what}.` } : { ok: false, text: "The radio isn't connected now." };
    } catch (e) {
      tuned = { ok: false, text: `The radio didn't tune to ${what}: ${errorText(e)}` };
    }
  }
  let comment = $state("");
  let pick = $state<Record<string, boolean>>(start.pick);
  let said = $state<string[]>([]);
  let busy = $state(false);
  let ready = $derived(!busy && khz != null && !offBand && spottable.some((p) => pick[p]));

  async function send() {
    const refs = spottable.filter((p) => pick[p]);
    if (!ready || khz == null) return;
    const freq_khz = khz;
    busy = true;
    const tuning = tuneRadio(freq_khz);
    try {
      said = await api.parkSpot(
        refs.map((reference) => ({ activator: view.setup.station.callsign, reference, freq_khz, mode, comment: comment.trim() })),
      );
      if (said.some((s) => !s.startsWith("✗"))) onspotted?.();
    } catch (e) {
      said = [errorText(e)];
    } finally {
      await tuning;
      busy = false;
    }
  }
</script>

<div class="spotform">
  <div class="row">
    <label class="freq"
      >MHz
      <input
        class="mono"
        bind:value={freq}
        oninput={() => (freqTyped = true)}
        inputmode="decimal"
        placeholder="14.220"
        autocomplete="off"
        spellcheck="false"
        bind:this={freqBox}
      /></label
    >
    <label
      >Mode
      <select bind:value={mode} onchange={() => (modeChosen = true)}>
        {#each view.contest.modes as m (m)}<option value={m}>{m}</option>{/each}
      </select>
    </label>
  </div>
  {#if offBand}<p class="small bad">Not on a band: type it in MHz, like 14.220.</p>{/if}
  <input bind:value={comment} placeholder="Comment, e.g. QRT at 0400z" aria-label="Comment" maxlength="60" />
  {#each spottable as p (p)}
    <label class="check"
      ><input type="checkbox" bind:checked={pick[p]} />
      {p} to {isWwff(p) || isSiota(p) ? "ParksnPeaks" : isWwbota(p) ? "WWBOTA" : isZlota(p) ? "the DX cluster only, if chosen in Settings (ontheair.nz needs its own sign-in)" : "POTA"}</label
    >
  {/each}
  {#each mine.filter(isAusParks) as p (p)}
    <p class="muted small">{p}: AUSParks takes spots only on its website, ausparks.com/spots.php, once you're logged in.</p>
  {/each}
  <div class="row">
    <button class="primary" onclick={send} disabled={!ready}>{busy ? "Spotting…" : "Spot"}</button>
    <button onclick={onclose}>{said.some((s) => !s.startsWith("✗")) ? "Close" : closeLabel}</button>
  </div>
  {#each said as s, i (i)}<p class="small" class:bad={s.startsWith("✗")}>{s}</p>{/each}
  {#if tuned}<p class="small" class:bad={!tuned.ok}>{tuned.text}</p>{/if}
</div>

<style>
  p {
    margin: 0;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
  }
  .bad {
    color: var(--bad);
  }
  .spotform {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px;
    margin: 4px 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-2);
    font-size: 0.8rem;
  }
  .spotform .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: end;
  }
  .spotform label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* Room for 144.2000 whatever the text size: the mode goes under it on a narrow phone, not over it. */
  .spotform label.freq {
    flex: 1 1 10ch;
    min-width: calc(10ch + 30px);
  }
  .spotform label.check {
    flex-direction: row;
    align-items: center;
    gap: 5px;
  }
  .spotform input:not([type="checkbox"]) {
    min-width: 0;
    width: 100%;
  }
</style>
