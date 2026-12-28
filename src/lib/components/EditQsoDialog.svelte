<script lang="ts">
  import { onMount, untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import { isMobile } from "$lib/platform";
  import {
    api,
    errorText,
    reportProblem,
    dateTimeText,
    isFutureQsoTime,
    parseDateTimeText,
    zoneLabel,
    type ContestDef,
    type Qso,
    type DxccEntity,
    type PlaceEdit,
    type QsoRow,
  } from "$lib/api";

  let {
    row,
    contest,
    qrzEnabled,
    onsave,
    ondelete,
    onclose,
  }: {
    row: QsoRow;
    contest: ContestDef;
    /** Whether QRZ.com lookups are on in Settings. */
    qrzEnabled: boolean;
    /** The edited contact, the contact as the edit began, its state and IOTA reference if they were changed, and its
     * country (DXCC number; 0 for the call's own) if that was. */
    onsave: (qso: Qso, was: Qso, places?: PlaceEdit, country?: number) => void;
    ondelete: (id: number) => void;
    onclose: () => void;
  } = $props();

  const r = untrack(() => $state.snapshot(row)) as QsoRow;
  let qso = $state<Qso>({
    id: r.id,
    time: r.time,
    call: r.call,
    band: r.band,
    mode: r.mode,
    freq_khz: r.freq_khz,
    sent_rst: r.sent_rst,
    sent_nr: r.sent_nr,
    sent_locator: r.sent_locator,
    rcvd_rst: r.rcvd_rst,
    rcvd_nr: r.rcvd_nr,
    rcvd_locator: r.rcvd_locator,
    operator: r.operator,
    sent_exch: r.sent_exch,
    rcvd_exch: r.rcvd_exch,
    name: r.name,
    qth: r.qth,
    comment: r.comment,
    qsl_sent: r.qsl_sent,
    qsl_rcvd: r.qsl_rcvd,
    lotw_sent: r.lotw_sent,
    lotw_rcvd: r.lotw_rcvd,
    eqsl_sent: r.eqsl_sent,
    eqsl_rcvd: r.eqsl_rcvd,
  });
  /** For awards: the station's state or province and IOTA reference. Sent only if changed, so a value these boxes
   * can't show (a state written out in full, from an import) isn't lost by saving something else. */
  /** A park activation's log: the other station's park is its exchange, edited there, not here. */
  const potaLog = untrack(() => contest.number_rules === "pota");
  /** A summit activation's log: likewise, the other station's summit is its exchange. */
  const sotaLog = untrack(() => contest.number_rules === "sota");
  const placesWas: PlaceEdit = { state: r.state ?? "", iota: r.iota ?? "", park: (r.park ?? "").replaceAll(",", ", "), summit: r.summit ?? "" };
  let places = $state<PlaceEdit>({ ...placesWas });
  /** The country, for when the one logged or imported is wrong (HRD Logbook gave A35TV Australia, #54): sent only if
   * changed. 0 is the call's own, from the country file. */
  const countryWas = r.dxcc ?? 0;
  let country = $state(countryWas);
  let entities = $state<DxccEntity[]>([]);
  /** Your note about this station: kept for it (every contact, any log), not with this contact alone. */
  let stationNote = $state("");
  let stationNoteWas = "";
  onMount(() => {
    api
      .callNote(r.call)
      .then((n) => {
        stationNoteWas = n ?? "";
        if (!stationNote) stationNote = stationNoteWas;
      })
      .catch(() => {});
    api
      .dxccEntities()
      .then((e) => (entities = [...e].sort((a, b) => a.name.localeCompare(b.name))))
      .catch(() => {});
  });
  // As the edit began: a QSL status left as it was keeps whatever is stored by the time it's saved.
  const was = $state.snapshot(qso) as Qso;
  let timeText = $state(dateTimeText(r.time));
  let futureTime = $derived(isFutureQsoTime(parseDateTimeText(timeText)));
  let error = $state("");
  let hasNr = $derived(contest.exchange.includes("serial"));
  let hasExch = $derived(contest.exchange.includes("number") || contest.exchange.includes("text"));
  let hasLoc = $derived(contest.exchange.includes("locator"));
  let hasRst = $derived(contest.exchange.includes("rst"));
  let general = $derived(contest.general);
  // An imported band or mode the list doesn't have stays selectable.
  let bandChoices = $derived(contest.bands.includes(r.band) ? contest.bands : [...contest.bands, r.band]);
  let modeChoices = $derived(contest.modes.includes(r.mode) ? contest.modes : [...contest.modes, r.mode]);

  let looking = $state(false);
  let lookupNote = $state("");
  let lookupBad = $state(false);

  /** Fill this contact's name, QTH, grid and state from QRZ.com: blanks only, what's already here is kept. */
  async function lookup() {
    const call = qso.call.trim();
    if (!call || looking) return;
    looking = true;
    lookupNote = "";
    lookupBad = false;
    try {
      let info = await api.qrzLookup(call);
      // A portable call (VK2YI/P) is listed under the part that names the station.
      if (!info && call.includes("/")) info = await api.qrzLookup(call.split("/").sort((a, b) => b.length - a.length)[0]);
      if (!info) {
        lookupNote = `${call.toUpperCase()} isn't on QRZ.com`;
        lookupBad = true;
        return;
      }
      const wanted: [string, "name" | "qth" | "rcvd_locator", string][] = [];
      if (general) {
        wanted.push(["name", "name", info.name], ["QTH", "qth", [info.city, info.state].filter(Boolean).join(" ")]);
      }
      if (general || hasLoc) wanted.push(["locator", "rcvd_locator", info.grid.toUpperCase().slice(0, 10)]);
      const filled: string[] = [];
      const kept: string[] = [];
      for (const [label, field, value] of wanted) {
        if (!value) continue;
        if (!qso[field].trim()) {
          qso[field] = value;
          filled.push(label);
        } else if (qso[field].trim().toLowerCase() !== value.toLowerCase()) {
          kept.push(`${label} (QRZ: ${value})`);
        }
      }
      // The state for WAS: a code (CT), only into a blank box.
      const st = info.state.trim().toUpperCase();
      if (general && /^[A-Z]{2,3}$/.test(st)) {
        if (!places.state.trim()) {
          places.state = st;
          filled.push("state");
        } else if (places.state.trim().toUpperCase() !== st) {
          kept.push(`state (QRZ: ${st})`);
        }
      }
      const said = [filled.length ? `Filled ${filled.join(", ")}.` : "", kept.length ? `Kept yours: ${kept.join(", ")}.` : ""].filter(Boolean);
      lookupNote = said.length ? said.join(" ") : "Nothing new: this contact already has what QRZ.com has.";
    } catch (e) {
      lookupNote = errorText(e);
      lookupBad = true;
    } finally {
      looking = false;
    }
  }

  const QSL_STATUS: [string, string][] = [
    ["", "—"],
    ["Y", "Yes"],
    ["N", "No"],
    ["R", "Requested"],
    ["Q", "Queued"],
    ["I", "Ignore"],
  ];
  type QslField = "qsl_sent" | "qsl_rcvd" | "lotw_sent" | "lotw_rcvd" | "eqsl_sent" | "eqsl_rcvd";
  const QSL_ROWS: [string, QslField, QslField][] = [
    ["QSL card", "qsl_sent", "qsl_rcvd"],
    ["LoTW", "lotw_sent", "lotw_rcvd"],
    ["eQSL", "eqsl_sent", "eqsl_rcvd"],
  ];

  function save() {
    const t = parseDateTimeText(timeText);
    if (!t) {
      error = `Time must be YYYY-MM-DD HH:MM (${zoneLabel()}).`;
      return;
    }
    // Only reports being changed are checked: imported ones may be anything.
    for (const [label, now, was] of [
      ["RST sent", qso.sent_rst, r.sent_rst],
      ["RST rcvd", qso.rcvd_rst, r.rcvd_rst],
    ] as const) {
      const problem = now !== was ? reportProblem(qso.mode, now) : null;
      if (problem) {
        error = `${label} ${problem}.`;
        return;
      }
    }
    // The box shows minutes: left as it was, the time keeps its seconds. Rounding them away would move the contact,
    // and an online log that matches to the second would take it for another.
    qso.time = timeText.trim() === dateTimeText(r.time) ? r.time : t;
    const changed =
      places.state.trim().toUpperCase() !== placesWas.state ||
      places.iota.trim().toUpperCase() !== placesWas.iota ||
      places.park.trim().toUpperCase() !== placesWas.park ||
      places.summit.trim().toUpperCase() !== placesWas.summit;
    // The station's note, if it was changed: kept apart from the contact, so it's saved on its own.
    if (stationNote.trim() !== stationNoteWas.trim() && qso.call.trim()) {
      api.setCallNote(qso.call.trim(), stationNote).catch((e) => (error = errorText(e)));
    }
    onsave(
      $state.snapshot(qso) as Qso,
      was,
      changed ? { state: places.state.trim(), iota: places.iota.trim(), park: places.park.trim(), summit: places.summit.trim() } : undefined,
      country !== countryWas ? country : undefined,
    );
  }

  /** On a phone, Delete takes a second tap: a thumb finds it too easily in a pile-up. */
  let confirming = $state(false);
  let confirmTimer: ReturnType<typeof setTimeout> | undefined;
  function del() {
    if (isMobile && !confirming) {
      confirming = true;
      clearTimeout(confirmTimer);
      confirmTimer = setTimeout(() => (confirming = false), 4000);
      return;
    }
    ondelete(qso.id);
  }
</script>

<Modal title={`Edit QSO with ${row.call}`} {onclose}>
  <div class="form">
    <div class="row">
      <label>Time ({zoneLabel()}) <input class="mono" bind:value={timeText} /></label>
      <label>Call <input class="mono" bind:value={qso.call} /></label>
    </div>
    <div class="lookup">
      <button
        onclick={lookup}
        disabled={!qrzEnabled || looking || !qso.call.trim()}
        title={qrzEnabled ? "Fill the blank name, QTH, grid and state from QRZ.com or HamQTH; what's already here is kept" : "Turn on QRZ.com or HamQTH in Settings first"}
      >
        {looking ? "Looking up…" : "Look up"}
      </button>
      {#if lookupNote}<span class="note" class:bad={lookupBad}>{lookupNote}</span>{/if}
    </div>
    {#if futureTime}
      <p class="warn">QSO time is in the future</p>
    {/if}
    <div class="row three">
      <label>
        Band
        <select bind:value={qso.band}>
          {#each bandChoices as b (b)}<option value={b}>{b}</option>{/each}
        </select>
      </label>
      <label>
        Mode
        <select bind:value={qso.mode}>
          {#each modeChoices as m (m)}<option value={m}>{m}</option>{/each}
        </select>
      </label>
      <label>Freq (kHz) <input class="mono" type="number" bind:value={qso.freq_khz} /></label>
    </div>
    <h3>Sent</h3>
    <div class="row three">
      {#if hasRst}<label>RST <input class="mono" bind:value={qso.sent_rst} /></label>{/if}
      {#if hasNr}<label>Nr <input class="mono" bind:value={qso.sent_nr} /></label>{/if}
      {#if hasExch}<label>{contest.number_label} <input class="mono" bind:value={qso.sent_exch} /></label>{/if}
      {#if hasLoc}<label>Locator <input class="mono" bind:value={qso.sent_locator} maxlength="10" /></label>{/if}
    </div>
    <h3>Received</h3>
    <div class="row three">
      {#if hasRst}<label>RST <input class="mono" bind:value={qso.rcvd_rst} /></label>{/if}
      {#if hasNr}<label>Nr <input class="mono" bind:value={qso.rcvd_nr} /></label>{/if}
      {#if hasExch}<label>{contest.number_label} <input class="mono" bind:value={qso.rcvd_exch} /></label>{/if}
      {#if hasLoc || general}
        <label>Locator <input class="mono" bind:value={qso.rcvd_locator} maxlength="10" /></label>
      {/if}
    </div>
    {#if general}
      <div class="row">
        <label>Name <input bind:value={qso.name} /></label>
        <label>QTH <input bind:value={qso.qth} /></label>
      </div>
      <label title="The station's country (DXCC entity): set it when the one logged or imported is wrong. From the call's prefix works it out again.">
        Country
        <select bind:value={country}>
          <option value={0}>From the call's prefix</option>
          {#if countryWas && !entities.some((e) => e.dxcc === countryWas)}<option value={countryWas}>{r.country ?? `DXCC ${countryWas}`}</option>{/if}
          {#each entities as e (e.dxcc)}<option value={e.dxcc}>{e.name} ({e.prefix})</option>{/each}
        </select>
      </label>
      <div class="row">
        <label title="A US state or Canadian province code (CT, ON), for Worked All States; any other country's code is kept too">
          State <input class="mono" bind:value={places.state} maxlength="3" placeholder="CT" spellcheck="false" />
        </label>
        <label title="The island group's IOTA reference, for the IOTA award">
          IOTA <input class="mono" bind:value={places.iota} maxlength="7" placeholder="OC-001" spellcheck="false" />
        </label>
        {#if !potaLog}
          <label title="The park the station was in, for the POTA, WWFF and AUSParks hunter awards: AU-1961 (POTA), VKFF-0195 (WWFF), AUS-0133 (AUSParks), or more than one with commas">
            Park <input class="mono" bind:value={places.park} placeholder="AU-1961" spellcheck="false" />
          </label>
        {/if}
        {#if !sotaLog}
          <label title="The summit the station was on, for SOTA chasers: association/region-number, like W4C/CM-001">
            Summit <input class="mono" bind:value={places.summit} placeholder="W4C/CM-001" spellcheck="false" />
          </label>
        {/if}
      </div>
      <label>Comment <input bind:value={qso.comment} /></label>
      <label title="Kept for this station, for every contact with it in any log, and shown as you type its call: who they are, what they like">
        Note about {qso.call.trim().toUpperCase() || "this station"}
        <input bind:value={stationNote} placeholder="e.g. club president, likes CW" />
      </label>
      <h3>QSL</h3>
      <div class="qsl">
        <span></span><span class="head">Sent</span><span class="head">Received</span>
        {#each QSL_ROWS as [label, sent, rcvd] (label)}
          <span>{label}</span>
          {#each [sent, rcvd] as field (field)}
            <select bind:value={qso[field]} aria-label="{label} {field.endsWith('sent') ? 'sent' : 'received'}">
              {#each QSL_STATUS as [v, text] (v)}<option value={v}>{text}</option>{/each}
            </select>
          {/each}
        {/each}
      </div>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
  </div>

  {#snippet footer()}
    <button class="danger" onclick={del}>{confirming ? "Tap again to delete" : "Delete"}</button>
    <span class="spacer"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={save}>Save</button>
  {/snippet}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.85rem;
  }
  .lookup {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .note {
    font-size: 0.8rem;
    color: var(--ok);
  }
  .note.bad {
    color: var(--bad);
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  /* A box can be narrower than an input's own width: three in a row then fit the window, not run off it. */
  .row > label {
    min-width: 0;
  }
  .row input,
  .row select {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
  }
  .row.three {
    grid-template-columns: 1fr 1fr 1fr;
  }
  .qsl {
    display: grid;
    grid-template-columns: auto 1fr 1fr;
    gap: 6px 8px;
    align-items: center;
    font-size: 0.85rem;
  }
  .qsl .head {
    color: var(--muted);
    font-size: 0.8rem;
  }
  h3 {
    margin: 6px 0 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    color: var(--label);
  }
  .spacer {
    flex: 1;
  }
  /* A phone: three boxes in a row is too tight for a thumb; two, and the QSL grid's boxes take what's left. */
  @media (max-width: 500px) {
    .row.three {
      grid-template-columns: 1fr 1fr;
    }
    .qsl {
      grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr);
    }
    .qsl select {
      min-width: 0;
      width: 100%;
    }
  }
  .warn {
    margin: 0;
    color: var(--warn);
    font-size: 0.85rem;
  }
</style>
