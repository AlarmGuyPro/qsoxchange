<script lang="ts">
  import { onMount } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { api, errorText, type DeviceStatus } from "$lib/api";

  let status = $state<DeviceStatus | null>(null);
  let deviceName = $state("");
  let error = $state("");
  let said = $state("");
  let busy = $state(false);

  onMount(() => {
    api.deviceStatus().then((s) => (status = s)).catch((e) => (error = errorText(e)));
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
        title: "Save this computer's pairing file",
        defaultPath: `${fileName(deviceName)}.qsoxpair`,
        filters: [{ name: "QSOXchange pairing file", extensions: ["qsoxpair"] }],
      });
      if (!path) return;
      status = await api.devicePairingFile(path, deviceName);
      deviceName = "";
      said = "Pairing file saved. On your desktop, open it with Settings › Other devices › Pair a device…";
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
      said = `Paired “${status.devices[0]?.name}”. Take its contacts with Log › Take a hand-off…`;
    });
  }

  function unpair(id: string, name: string) {
    act(async () => {
      status = await api.deviceUnpair(id);
      said = `Unpaired “${name}”: its hand-offs are refused from now on. What it handed over before stays.`;
    });
  }

  const date = (iso: string) => new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  const active = $derived(status?.devices.filter((d) => !d.unpaired) ?? []);
</script>

<div class="devices">
  <p class="muted">
    Log in the field on another computer, such as a laptop, then hand the contacts to your desktop. The desktop keeps the log and does the
    uploads to LoTW, eQSL, Club Log and QRZ. Pair each field computer with the desktop once, here; after that, Log › Send to desktop… and
    Log › Take a hand-off… do the rest. Each contact comes over once, however often it's sent.
  </p>

  <section>
    <h3>This computer as the desktop</h3>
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
      <p class="muted small">No field computers are paired with this one yet.</p>
    {/if}
    <div class="row">
      <button onclick={pairDevice} disabled={busy} title="Open the pairing file the field computer saved">Pair a device…</button>
    </div>
  </section>

  <section>
    <h3>This computer in the field</h3>
    {#if status?.paired_with}
      <p>
        Paired as <strong>{status.paired_with.device_name}</strong>{status.paired_with.desktop_name ? ` with ${status.paired_with.desktop_name}` : ""}
        <span class="muted small">on {date(status.paired_with.paired)}</span>. Send a log with Log › Send to desktop…
      </p>
      <details>
        <summary class="small">Pair again</summary>
        <p class="muted small">A new pairing file, with a new key: the desktop must open it before it takes this computer's hand-offs again.</p>
        <div class="row">
          <input bind:value={deviceName} placeholder={status.paired_with.device_name} maxlength="60" />
          <button onclick={makePairingFile} disabled={busy || !deviceName.trim()}>Save pairing file…</button>
        </div>
      </details>
    {:else}
      <p class="muted small">
        To log on this computer and hand the contacts to your desktop, name it and save its pairing file, then open that file on the desktop
        with <strong>Pair a device…</strong> (a USB stick, email or shared folder will carry it).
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

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 620px;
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
    max-width: 30ch;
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
