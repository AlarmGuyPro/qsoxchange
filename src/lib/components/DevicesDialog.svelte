<script lang="ts">
  import { onMount } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api, errorText, type DeviceStatus, type HandoffPreview, type LogInfo, type LogView } from "$lib/api";

  let {
    onclose,
    onview,
    onopenlog,
    logOpen = false,
  }: {
    onclose: () => void;
    /** The open log's new view, when a hand-off added to it. */
    onview: (view: LogView) => void;
    /** Open a log by id (the one a hand-off went into). */
    onopenlog: (id: number) => void;
    /** A log is open, to send. */
    logOpen?: boolean;
  } = $props();

  let status = $state<DeviceStatus | null>(null);
  let logs = $state<LogInfo[]>([]);
  let deviceName = $state("");
  let error = $state("");
  let said = $state("");
  let busy = $state(false);
  /** A hand-off file checked and waiting to be taken. */
  let incoming = $state<{ path: string; preview: HandoffPreview } | null>(null);
  /** Where a first hand-off goes: "new", or a log's id. */
  let target = $state<"new" | number>("new");
  /** The log the last hand-off went into, to open. */
  let wentTo = $state<number | null>(null);

  onMount(async () => {
    try {
      status = await api.deviceStatus();
      logs = (await api.databaseStatus()).logs;
    } catch (e) {
      error = errorText(e);
    }
  });

  async function act(f: () => Promise<void>) {
    busy = true;
    error = "";
    said = "";
    try {
      await f();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const fileName = (s: string) => s.replace(/[^\w-]+/g, "-").replace(/^-+|-+$/g, "") || "device";

  function makePairingFile() {
    act(async () => {
      const path = await save({
        title: "Save this device's pairing file",
        defaultPath: `${fileName(deviceName)}.qsoxpair`,
        filters: [{ name: "QSOXchange pairing file", extensions: ["qsoxpair"] }],
      });
      if (!path) return;
      status = await api.devicePairingFile(path, deviceName);
      said = "Pairing file saved. Open it on your desktop with Other devices › Pair a device…";
    });
  }

  function sendLog() {
    act(async () => {
      const path = await save({
        title: "Save the hand-off for your desktop",
        defaultPath: `${fileName(status?.paired_with?.device_name ?? "handoff")}-handoff.adi`,
        filters: [{ name: "ADIF hand-off", extensions: ["adi"] }],
      });
      if (!path) return;
      const n = await api.handoffWrite(path);
      said = `Saved ${n === 1 ? "1 contact" : `${n.toLocaleString()} contacts`}. Open the file on your desktop with Other devices › Take a hand-off…. Sending it again is harmless: contacts it has already are skipped.`;
    });
  }

  function pairDevice() {
    act(async () => {
      const path = await open({
        title: "Open a device's pairing file",
        multiple: false,
        filters: [{ name: "QSOXchange pairing file", extensions: ["qsoxpair"] }],
      });
      if (typeof path !== "string") return;
      status = await api.devicePairFromFile(path);
      said = `Paired “${status.devices[0]?.name}”. Its hand-offs can come here now.`;
    });
  }

  function unpair(id: string, name: string) {
    act(async () => {
      status = await api.deviceUnpair(id);
      said = `Unpaired “${name}”: its hand-offs are refused from now on. What it handed over before stays.`;
    });
  }

  function chooseHandoff() {
    act(async () => {
      const path = await open({ title: "Open a hand-off file", multiple: false, filters: [{ name: "ADIF hand-off", extensions: ["adi", "adif"] }] });
      if (typeof path !== "string") return;
      incoming = { path, preview: await api.handoffInspect(path) };
      target = "new";
      wentTo = null;
    });
  }

  function take() {
    const now = incoming;
    if (!now) return;
    act(async () => {
      const into = now.preview.log_id != null ? null : target === "new" ? { kind: "new_log" as const } : { kind: "log" as const, id: target };
      const r = await api.handoffReceive(now.path, into);
      incoming = null;
      if (r.view) onview(r.view);
      else wentTo = r.log_id;
      logs = (await api.databaseStatus()).logs;
      said =
        `Added ${r.added === 1 ? "1 contact" : `${r.added.toLocaleString()} contacts`}` +
        (r.repeats ? `; ${r.repeats.toLocaleString()} ${r.repeats === 1 ? "was" : "were"} here already` : "") +
        ".";
    });
  }

  const date = (iso: string) => new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  const active = $derived(status?.devices.filter((d) => !d.unpaired) ?? []);
</script>

<Modal title="Other devices" {onclose}>
  <div class="devices">
    <p class="muted">
      Log in the field on another device, such as a laptop, then hand the contacts to your desktop. The desktop keeps the log and does the
      uploads to LoTW, eQSL, Club Log and QRZ. Each contact comes over once, however often it's sent.
    </p>

    <section>
      <h3>Contacts handed to this computer</h3>
      {#if active.length}
        <ul class="list">
          {#each active as d (d.id)}
            <li>
              <span><strong>{d.name}</strong> <span class="muted small">paired {date(d.paired)}</span></span>
              <button class="small" onclick={() => unpair(d.id, d.name)} disabled={busy} title="A lost device: refuse its hand-offs from now on">Unpair</button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted small">No devices are paired with this computer yet.</p>
      {/if}
      <div class="row">
        <button onclick={pairDevice} disabled={busy} title="Open the pairing file the other device saved">Pair a device…</button>
        <button onclick={chooseHandoff} disabled={busy || !active.length}>Take a hand-off…</button>
      </div>
      {#if incoming}
        {@const p = incoming.preview}
        <div class="incoming">
          <p>
            <strong>{p.contacts.toLocaleString()} {p.contacts === 1 ? "contact" : "contacts"}</strong> from <strong>{p.device_name}</strong>, log
            “{p.log_name}”.
          </p>
          {#if p.log_id != null}
            <p class="muted small">They go into “{p.log_name_here}”, as before.</p>
          {:else}
            <label>
              Put them in
              <select bind:value={target}>
                <option value="new">A new log, “{p.log_name}”</option>
                {#each logs as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
              </select>
            </label>
          {/if}
          <div class="row">
            <button class="primary" onclick={take} disabled={busy}>Take them</button>
            <button onclick={() => (incoming = null)} disabled={busy}>Cancel</button>
          </div>
        </div>
      {/if}
      {#if wentTo != null}
        <button class="link" onclick={() => onopenlog(wentTo!)}>Open that log</button>
      {/if}
    </section>

    <section>
      <h3>This computer in the field</h3>
      {#if status?.paired_with}
        <p>
          Paired as <strong>{status.paired_with.device_name}</strong>{status.paired_with.desktop_name ? ` with ${status.paired_with.desktop_name}` : ""}
          <span class="muted small">on {date(status.paired_with.paired)}</span>.
        </p>
        <div class="row">
          <button class="primary" onclick={sendLog} disabled={busy || !logOpen} title={logOpen ? "" : "Open the log to send first"}>
            Send this log to the desktop…
          </button>
        </div>
        <details>
          <summary class="small">Pair again</summary>
          <p class="muted small">A new pairing file, with a new key: the desktop must open it before it takes this device's hand-offs again.</p>
          <div class="row">
            <input bind:value={deviceName} placeholder={status.paired_with.device_name} maxlength="60" />
            <button onclick={makePairingFile} disabled={busy || !deviceName.trim()}>Save pairing file…</button>
          </div>
        </details>
      {:else}
        <p class="muted small">
          To log on this computer and hand the contacts to your desktop, name it and save its pairing file, then open that file on the
          desktop with <strong>Pair a device…</strong> (a USB stick, email or shared folder will carry it).
        </p>
        <div class="row">
          <input bind:value={deviceName} placeholder="Field laptop" maxlength="60" />
          <button onclick={makePairingFile} disabled={busy || !deviceName.trim()}>Save pairing file…</button>
        </div>
      {/if}
    </section>

    {#if error}<p class="bad">{error}</p>{/if}
    {#if said}<p class="ok">{said}</p>{/if}
  </div>
  {#snippet footer()}
    <button onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(520px, 85vw);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--accent);
  }
  p {
    margin: 0;
    font-size: 0.9rem;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
  }
  .ok {
    color: var(--ok);
  }
  .bad {
    color: var(--bad);
  }
  .row {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: center;
  }
  .row input {
    flex: 1;
    min-width: 12ch;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .list li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .incoming {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-2);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.8rem;
    color: var(--label);
  }
  .link {
    align-self: flex-start;
    background: none;
    border: none;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
  }
  summary {
    cursor: pointer;
    color: var(--muted);
  }
  details[open] {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
