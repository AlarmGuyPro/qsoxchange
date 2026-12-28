<script lang="ts">
  import { onMount } from "svelte";
  import { isMobile } from "$lib/platform";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import ConnectionCheck from "./ConnectionCheck.svelte";
  import FirewallHelp from "./FirewallHelp.svelte";
  import HandoffHistory from "./HandoffHistory.svelte";
  import { api, errorText, PAIR_CLOSED_EVENT, type DeviceStatus, type FoundLogger, type ListenStatus } from "$lib/api";

  let { onclusterlogin }: {
    /** Pairing as a field logger gave it its own DX cluster name: keep it in the settings being edited. */
    onclusterlogin?: (login: string) => void;
  } = $props();

  let status = $state<DeviceStatus | null>(null);
  let listening = $state<ListenStatus | null>(null);
  /** The main logger's name, as field loggers see it. */
  let mainName = $state("");
  let port = $state(7374);
  /** This computer's name, as the main logger sees it, when it goes to the field. */
  let deviceName = $state("");
  let found = $state<FoundLogger[] | null>(null);
  let finding = $state(false);
  let typed = $state("");
  /** A pairing under way from this field logger: the code to compare, and whether it's been accepted here. */
  let pairing = $state<{ code: string; desktop_name: string; accepted: boolean } | null>(null);
  let error = $state("");
  let said = $state("");
  /** The connection check, open, and the address it checks ("" for the paired main logger). */
  let checking = $state<{ address: string } | null>(null);
  let busy = $state(false);

  onMount(() => {
    api.deviceStatus().then((s) => (status = s)).catch((e) => (error = errorText(e)));
    api.handoffListenStatus().then((l) => {
      listening = l;
      mainName = l.name;
      port = l.port;
    });
    // A field logger paired here while this was open: show it in the list.
    const unlisten = listen<{ paired: boolean }>(PAIR_CLOSED_EVENT, (e) => {
      if (e.payload.paired) api.deviceStatus().then((s) => (status = s)).catch(() => {});
    });
    return () => {
      unlisten.then((f) => f());
      // Leaving Settings mid-pairing: let the main logger know.
      if (pairing) api.handoffPairFinish(false).catch(() => {});
    };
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

  // ---- The main logger.

  function setListening(on: boolean) {
    act(async () => {
      listening = await api.handoffSetListening(on, mainName.trim() || null);
      mainName = listening.name;
      if (on) said = "Listening. Now, on the field logger, open Settings › Other devices and press Find my main logger.";
    });
  }

  function savePort() {
    if (!listening || port === listening.port) return;
    act(async () => {
      try {
        listening = await api.handoffSetListening(listening!.on, null, Number(port) || 7374);
      } finally {
        port = listening!.port;
      }
      said = `Listening on port ${listening.port} now. Allow it through this computer's firewall, and on the field logger type the address with :${listening.port} on the end.`;
    });
  }

  function saveName() {
    if (!listening || mainName.trim() === listening.name) return;
    act(async () => {
      listening = await api.handoffSetListening(listening!.on, mainName.trim() || null);
      mainName = listening.name;
    });
  }

  function unpair(id: string, name: string) {
    act(async () => {
      status = await api.deviceUnpair(id);
      said = `Unpaired “${name}”: what it sends is refused from now on. What it sent before stays.`;
    });
  }

  // ---- The field logger.

  function find() {
    finding = true;
    error = "";
    said = "";
    found = null;
    api
      .handoffFind()
      .then((f) => (found = f))
      .catch((e) => (error = errorText(e)))
      .finally(() => (finding = false));
  }

  function pairWith(address: string) {
    checking = null;
    act(async () => {
      try {
        const p = await api.handoffPairStart(address, deviceName);
        pairing = { ...p, accepted: false };
      } catch (e) {
        // Couldn't get there: check why, step by step.
        checking = { address };
        throw e;
      }
    });
  }

  function answer(accept: boolean) {
    if (!pairing) return;
    if (accept) pairing.accepted = true;
    const name = pairing.desktop_name;
    act(async () => {
      try {
        status = await api.handoffPairFinish(accept);
        said = `Paired with ${name}. To send a log there, use Log › Send to main logger.` + clusterNote(status);
        found = null;
        deviceName = "";
      } finally {
        pairing = null;
      }
    });
  }

  /** What pairing did to the DX cluster name, if anything. */
  function clusterNote(s: DeviceStatus): string {
    if (!s.cluster_login) return "";
    onclusterlogin?.(s.cluster_login);
    return ` The DX cluster sees this ${isMobile ? "phone" : "computer"} as ${s.cluster_login}, so it and the main logger can both be logged in (change it under DX cluster).`;
  }

  // ---- The file way, with no network.

  const fileName = (s: string) => s.replace(/[^\w-]+/g, "-").replace(/^-+|-+$/g, "") || "device";
  let fileDeviceName = $state("");

  function makePairingFile() {
    act(async () => {
      // A phone has no folders to save in: the file goes to the share sheet, to get it to the main logger.
      if (isMobile) {
        const path = await api.sharePath(`${fileName(fileDeviceName)}.qsoxpair`);
        status = await api.devicePairingFile(path, fileDeviceName);
        await api.shareFiles([path], "QSOXchange pairing file");
        fileDeviceName = "";
        said = "Pairing file ready: send it to the main logger (email, Drive, Nearby Share) and open it there with Open a pairing file…." + clusterNote(status);
        return;
      }
      const path = await save({
        title: "Save this computer's pairing file",
        defaultPath: `${fileName(fileDeviceName)}.qsoxpair`,
        filters: [{ name: "QSOXchange pairing file", extensions: ["qsoxpair"] }],
      });
      if (!path) return;
      status = await api.devicePairingFile(path, fileDeviceName);
      fileDeviceName = "";
      said = "Pairing file saved. Carry it to the main logger and open it there with Open a pairing file…." + clusterNote(status);
    });
  }

  function pairFromFile() {
    act(async () => {
      const path = await open({
        title: "Open a field logger's pairing file",
        multiple: false,
        filters: [{ name: "QSOXchange pairing file", extensions: ["qsoxpair"] }],
      });
      if (typeof path !== "string") return;
      status = await api.devicePairFromFile(path);
      said = `Paired “${status.devices[0]?.name}”. Take its files with Log › Take a hand-off file….`;
    });
  }

  const date = (iso: string) => new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  const active = $derived(status?.devices.filter((d) => !d.unpaired) ?? []);
  /** Which this computer is, once it's set up: the other part is tucked away, so each shows only what it needs. */
  const role = $derived(listening?.on || active.length ? "main" : status?.paired_with || pairing || found ? "field" : "none");
</script>

<div class="devices">
  <p class="muted">
    Log away from home on a <strong>field logger</strong> (a laptop, phone or tablet), then send the contacts to your
    <strong>main logger</strong>, the computer at home that keeps your logs and does the uploads to LoTW, eQSL, Club Log and QRZ.
    Pair each field logger with it once, on the same network; after that sending is one menu item. A contact only ever comes over
    once, however often it's sent.
  </p>

  {#snippet mainLogger()}
    <label class="check">
      <input type="checkbox" checked={listening?.on ?? false} disabled={busy || !listening} onchange={(e) => setListening(e.currentTarget.checked)} />
      Let my field loggers pair and send here
    </label>
    {#if listening?.on}
      <div class="row">
        <span class="muted small">Its name</span>
        <input bind:value={mainName} onblur={saveName} onkeydown={(e) => e.key === "Enter" && saveName()} maxlength="60" />
      </div>
      <div class="row">
        <span class="muted small">Port</span>
        <input class="port" type="number" min="1024" max="65535" bind:value={port} onblur={savePort} onkeydown={(e) => e.key === "Enter" && savePort()} />
        <span class="muted small">{port === 7374 ? "TCP and UDP; leave it unless something else uses 7374" : "TCP and UDP; Find my main logger only looks on 7374"}</span>
      </div>
      <p class="muted small">
        Field loggers find it by that name{listening.addresses.length ? `, or at ${listening.addresses.join(" or ")}` : ""}. Your firewall may ask
        whether to allow QSOXchange: allow it on private networks.
      </p>
      <details>
        <summary class="small">Field loggers can't connect? Firewall help</summary>
        <FirewallHelp port={listening.port} address={listening.addresses[0]?.split(":")[0] ?? ""} />
      </details>
    {:else}
      <p class="muted small">Off: this computer opens no port. Turn it on to pair a field logger, and leave it on to take what they send.</p>
    {/if}
    {#if active.length}
      <h4>Paired field loggers</h4>
      <ul class="list">
        {#each active as d (d.id)}
          <li>
            <span><strong>{d.name}</strong> <span class="muted small">paired {date(d.paired)}</span></span>
            <button class="small" onclick={() => unpair(d.id, d.name)} disabled={busy} title="A lost computer: refuse what it sends from now on">Unpair</button>
          </li>
        {/each}
      </ul>
    {/if}
  {/snippet}
  {#snippet fieldComputer()}
    {#if pairing}
      <div class="code-box">
        <p>Pairing with <strong>{pairing.desktop_name}</strong>. Both screens should show:</p>
        <p class="code">{pairing.code}</p>
        {#if pairing.accepted}
          <p class="muted small">Accepted here. Now press Accept on the main logger…</p>
          <div class="row"><button onclick={() => answer(false)}>Cancel</button></div>
        {:else}
          <p class="muted small">Only accept if the numbers match. Then press Accept on the main logger too.</p>
          <div class="row">
            <button class="primary" onclick={() => answer(true)}>Accept</button>
            <button onclick={() => answer(false)}>Cancel</button>
          </div>
        {/if}
      </div>
    {:else if status?.paired_with && !found}
      <p>
        Paired as <strong>{status.paired_with.device_name}</strong>{status.paired_with.desktop_name ? ` with ${status.paired_with.desktop_name}` : ""}
        <span class="muted small">on {date(status.paired_with.paired)}</span>.
      </p>
      <p class="muted small">
        Send a log home with Log › Send to main logger.{status.paired_with.address ? ` It's at ${status.paired_with.address}.` : ""}
      </p>
      {#if status.paired_with.address && !checking}
        <div class="row"><button class="small" onclick={() => (checking = { address: "" })}>Check the connection</button></div>
      {/if}
      <details>
        <summary class="small">Pair again</summary>
        <div class="row">
          <input bind:value={deviceName} placeholder={status.paired_with.device_name} maxlength="60" />
          <button onclick={find} disabled={busy || finding || !deviceName.trim()}>{finding ? "Looking…" : "Find my main logger"}</button>
        </div>
      </details>
    {:else}
      <ol class="steps small">
        <li>On the main logger, tick <strong>Let my field loggers pair and send here</strong> in this same Settings tab.</li>
        <li>Here, name this {isMobile ? "phone" : "computer"} and press <strong>Find my main logger</strong>.</li>
        <li>Check both screens show the same code, and press Accept on both.</li>
      </ol>
      <div class="row">
        <input bind:value={deviceName} placeholder={isMobile ? "My phone" : "Field laptop"} maxlength="60" />
        <button class="primary" onclick={find} disabled={busy || finding || !deviceName.trim()}>{finding ? "Looking…" : "Find my main logger"}</button>
      </div>
    {/if}
    {#if found && !pairing}
      {#if found.length}
        <ul class="list">
          {#each found as f (f.address)}
            <li>
              <span><strong>{f.name}</strong> <span class="muted small">{f.address}</span></span>
              <button class="small primary" onclick={() => pairWith(f.address)} disabled={busy}>Pair</button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted small">
          None found. Is the main logger's switch on, and is this computer on the same network? Or type its address (on a different network,
          such as over Tailscale, you always type it, with :port on the end if the main logger isn't on 7374):
        </p>
      {/if}
      <div class="row">
        <input bind:value={typed} placeholder="192.168.1.20" maxlength="120" />
        <button onclick={() => pairWith(typed)} disabled={busy || !typed.trim()}>Pair at this address</button>
        <button class="small" onclick={() => (checking = { address: typed })} disabled={busy || !typed.trim()}>Check the connection</button>
      </div>
    {/if}
    {#if checking && !pairing}
      {#key checking}
        <div class="checking">
          <h4>Checking the connection{checking.address ? ` to ${checking.address}` : ""}</h4>
          <ConnectionCheck address={checking.address || status?.paired_with?.address || ""} />
          <div class="row"><button class="small" onclick={() => (checking = null)}>Close</button></div>
        </div>
      {/key}
    {/if}
  {/snippet}

  {#if isMobile}
    <!-- A phone is the one going out: it doesn't take other devices' pairings and files (that's the main logger at home). -->
    <section>
      <h3>This phone is a field logger</h3>
      {@render fieldComputer()}
    </section>
  {:else if role === "field"}
    <section>
      <h3>{isMobile ? "This phone is a field logger" : "This is a field logger"}</h3>
      {@render fieldComputer()}
    </section>
    <details class="other">
      <summary class="small">Use this computer as a main logger instead</summary>
      {@render mainLogger()}
    </details>
  {:else}
    <section>
      <h3>This is my main logger</h3>
      {@render mainLogger()}
    </section>
    {#if role === "main"}
      <details class="other">
        <summary class="small">Use this computer as a field logger instead</summary>
        {@render fieldComputer()}
      </details>
    {:else}
      <section>
        <h3>{isMobile ? "This phone is a field logger" : "This is a field logger"}</h3>
        {@render fieldComputer()}
      </section>
    {/if}
  {/if}

  <details class="files">
    <summary>Hand-off history</summary>
    <HandoffHistory />
  </details>

  <details class="files">
    <summary>No network? Pair and send with files instead</summary>
    <p class="muted small">
      {#if isMobile}
        For when the phone and the main logger can't reach each other: the files go by email, Drive or Nearby Share.
      {:else}
        For when the two can't reach each other. Carry the files on a USB stick, by email or in a shared folder.
      {/if}
    </p>
    <h4>On the field logger</h4>
    <div class="row">
      <input bind:value={fileDeviceName} placeholder={isMobile ? "My phone" : "Field laptop"} maxlength="60" />
      <button onclick={makePairingFile} disabled={busy || !fileDeviceName.trim()}>{isMobile ? "Send a pairing file…" : "Save a pairing file…"}</button>
    </div>
    <p class="muted small">Then {isMobile ? "send" : "save"} each log with Log › {isMobile ? "Send" : "Save"} a hand-off file….</p>
    <h4>On the main logger</h4>
    {#if isMobile}
      <p class="muted small">Open the pairing file with Settings › Other devices › Open a pairing file…, and each log with Log › Take a hand-off file….</p>
    {:else}
      <div class="row">
        <button onclick={pairFromFile} disabled={busy}>Open a pairing file…</button>
      </div>
      <p class="muted small">Then take each log with Log › Take a hand-off file….</p>
    {/if}
  </details>

  {#if error}<p class="bad">{error}</p>{/if}
  {#if said}<p class="ok">{said}</p>{/if}
</div>

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 620px;
  }
  section,
  .files,
  .other {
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
  h4 {
    margin: 4px 0 0;
    font-size: 0.8rem;
    color: var(--label);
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
  label.check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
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
    max-width: 30ch;
  }
  .row input.port {
    flex: 0 0 9ch;
    min-width: 9ch;
  }
  .steps {
    margin: 0;
    padding-left: 1.4em;
    color: var(--muted);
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
    max-width: 420px;
  }
  .checking {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 8px;
  }
  .code-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .code {
    font-size: 1.8rem;
    font-family: var(--mono, monospace);
    letter-spacing: 0.1em;
    color: var(--accent);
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
