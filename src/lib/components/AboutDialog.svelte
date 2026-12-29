<script lang="ts">
  import { isMobile } from "$lib/platform";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Brand from "./Brand.svelte";
  import Modal from "./Modal.svelte";
  import ReportIssue from "./ReportIssue.svelte";
  import { checkForUpdate, checkPhoneUpdate, restartNow, reviewUpdate, STORE_BUILD, updates } from "$lib/updates.svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, errorText } from "$lib/api";

  let {
    version,
    checkUpdates = true,
    oncheckupdates,
    openDatabase = true,
    onopendatabase,
    onsetup,
    onresetlayout,
    onclose,
  }: {
    version: string;
    /** Look for a new version at startup. */
    checkUpdates?: boolean;
    oncheckupdates?: (on: boolean) => void;
    /** Open the last database at startup. */
    openDatabase?: boolean;
    onopendatabase?: (on: boolean) => void;
    /** Run the setup guide again. */
    onsetup?: () => void;
    /** Put the panels back in their first order and size. */
    onresetlayout?: () => void;
    onclose: () => void;
  } = $props();

  /** A release's notes as plain text: what's new (not how to install), without the markdown. */
  function plainNotes(body: string): string {
    const text = body.replace(/\r\n/g, "\n");
    const start = text.search(/^#+ What's new\s*$/m);
    const end = text.search(/^The full list of changes/m);
    return (start >= 0 ? text.slice(text.indexOf("\n", start) + 1, end > start ? end : undefined) : text)
      .replace(/^#+\s*/gm, "")
      .replace(/\*\*|`/g, "")
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  }

  /** The diagnostics report: copied, or saved as a file, for the user to send. */
  let diagSaid = $state("");
  let diagBad = $state(false);
  let diagBusy = $state(false);

  async function diagnostics(how: "copy" | "save" | "share") {
    diagBusy = true;
    diagSaid = "";
    diagBad = false;
    try {
      if (how === "share") {
        // On a phone: the share sheet, to email it or save it for a GitHub issue.
        await api.diagnosticsShare();
        diagSaid = "Send it by email, or save it and attach it to a GitHub issue (Report a problem, above).";
      } else if (how === "copy") {
        await navigator.clipboard.writeText(await api.diagnostics());
        diagSaid = "Copied: paste it into an email or a GitHub issue.";
      } else {
        const day = new Date().toISOString().slice(0, 10);
        const path = await save({
          title: "Save the diagnostics report",
          defaultPath: `QSOXchange diagnostics ${day}.txt`,
          filters: [{ name: "Text", extensions: ["txt"] }],
        });
        if (!path) return;
        const file = path.toLowerCase().endsWith(".txt") ? path : `${path}.txt`;
        await api.diagnosticsSave(file);
        diagSaid = `Saved as ${file}: attach it to an email or a GitHub issue.`;
      }
    } catch (e) {
      diagSaid = errorText(e);
      diagBad = true;
    } finally {
      diagBusy = false;
    }
  }

  const github = "https://github.com/ezypezy22/qsoxchange";
  const openvkcl = "https://github.com/zl2brg/openvkcl";
  const gpl = "https://www.gnu.org/licenses/gpl-3.0.html";
  const kofi = "https://ko-fi.com/ezypezy";
  /** Report a problem or suggest an idea: a new GitHub issue, written here and filled in. */
  let reporting = $state(false);
</script>

<!-- Escape with Report open closes only that. -->
<Modal title="About QSOXchange" onclose={() => reporting || onclose()}>
  <div class="about">
    <div class="top">
      <div>
        <h3><Brand size={30} /></h3>
        <p class="muted">Version {version}</p>
      </div>
      <button class="report" onclick={() => (reporting = true)} title="Write it here: it opens as a new GitHub issue in your browser, with the version, system and radio filled in and the diagnostics report ready to paste">
        Report a problem or suggest an idea
      </button>
    </div>
    <p>A contest and DX logger for amateur radio.</p>
    <p class="support">
      QSOXchange is free. Signing the installers and the tools it's made with cost money every month and year: if it's
      useful to you, a tip on <a href={kofi} onclick={(e) => (e.preventDefault(), openUrl(kofi))}>Ko-fi</a> helps keep it
      going.
    </p>
    <div class="updates">
      {#if updates.installed && updates.available}
        <button class="primary" onclick={restartNow}>Restart to start {updates.available.version}</button>
      {:else if updates.available}
        <button
          class="primary"
          onclick={() => {
            onclose();
            reviewUpdate();
          }}
          disabled={updates.installing}
        >
          {updates.installing ? "Updating…" : `What's new in ${updates.available.version}…`}
        </button>
      {:else if STORE_BUILD}
        <span class="small">New versions come from the Microsoft Store, which installs them by itself.</span>
      {:else if isMobile}
        <!-- No updater on Android: a new version is a new APK, downloaded and installed over this one. -->
        {#if updates.phone}
          <button class="primary" onclick={() => openUrl(updates.phone!.apk)} title="Download it in your browser, then open it to install it over this one: your logs stay">Download {updates.phone.version} (APK)</button>
        {:else}
          <button onclick={() => checkPhoneUpdate(false)} disabled={updates.checking}>{updates.checking ? "Looking…" : "Check for updates"}</button>
        {/if}
        <button onclick={() => openUrl(`${github}/releases/latest`)} title="The newest release on GitHub, with what's new in it">What's new…</button>
      {:else}
        <button onclick={() => checkForUpdate(false)} disabled={updates.checking}>
          {updates.checking ? "Looking…" : "Check for updates"}
        </button>
      {/if}
      {#if updates.message}<span class:bad={updates.error}>{updates.message}</span>{/if}
    </div>
    {#if updates.available?.body}<p class="notes small">{plainNotes(updates.available.body)}</p>{/if}
    {#if oncheckupdates && !STORE_BUILD}
      <label class="check small">
        <input type="checkbox" checked={checkUpdates} onchange={(e) => oncheckupdates(e.currentTarget.checked)} />
        Look for a new version when QSOXchange starts
      </label>
    {/if}
    {#if onopendatabase}
      <label class="check small">
        <input type="checkbox" checked={openDatabase} onchange={(e) => onopendatabase(e.currentTarget.checked)} />
        Open my database (and its last log) when QSOXchange starts
      </label>
    {/if}
    <!-- The setup guide and the panel layout are the desktop's: a phone has its quick start and field view. -->
    {#if !isMobile && (onsetup || onresetlayout)}
      <p class="actions">
        {#if onsetup}<button onclick={onsetup}>Run the setup guide…</button>{/if}
        {#if onresetlayout}
          <button onclick={onresetlayout} title="The tiles and the spectrum, entry line and log back in their first order, the side panel its first width, and the view you're in (Minimal, Standard or Advanced) back to the panels it started with">
            Reset panel layout
          </button>
        {/if}
      </p>
    {/if}
    <div class="diag">
      <p class="small">
        <b>Something not working?</b> A diagnostics report tells the developers what QSOXchange is doing: its version,
        connections, recent messages and errors, and your settings. Passwords, keys and tokens are left out.
      </p>
      <p class="actions">
        {#if isMobile}
          <button onclick={() => diagnostics("share")} disabled={diagBusy}>Share diagnostics report</button>
          <button onclick={() => diagnostics("copy")} disabled={diagBusy}>Copy it</button>
        {:else}
          <button onclick={() => diagnostics("copy")} disabled={diagBusy}>Copy diagnostics report</button>
          <button onclick={() => diagnostics("save")} disabled={diagBusy}>Save as a file…</button>
        {/if}
      </p>
      {#if diagSaid}<p class="small" class:bad={diagBad}>{diagSaid}</p>{/if}
    </div>
    <dl>
      <dt>Maintainer</dt>
      <dd>VK2YI</dd>
      <dt>Project</dt>
      <dd><a href={github} onclick={(e) => (e.preventDefault(), openUrl(github))}>{github}</a></dd>
      <dt>Based on</dt>
      <dd>
        <a href={openvkcl} onclick={(e) => (e.preventDefault(), openUrl(openvkcl))}>OpenVKCL</a>, by Simon Eatough (ZL2BRG)
      </dd>
      <dt>Licence</dt>
      <dd><a href={gpl} onclick={(e) => (e.preventDefault(), openUrl(gpl))}>GNU GPL version 3 or later</a></dd>
    </dl>
    <p class="muted small">
      © 2026 VK2YI and contributors. Based on OpenVKCL, by Simon Eatough (ZL2BRG). QSOXchange is free software: you can
      redistribute and modify it under the terms of the GNU General Public License. It comes with ABSOLUTELY NO
      WARRANTY.
    </p>
    <p class="muted small">Radio control uses <a href="https://hamlib.github.io" onclick={(e) => (e.preventDefault(), openUrl("https://hamlib.github.io"))}>Hamlib</a>.</p>
  </div>

  {#snippet footer()}
    <button class="primary" onclick={onclose}>Close</button>
  {/snippet}
</Modal>

{#if reporting}
  <ReportIssue onclose={() => (reporting = false)} />
{/if}

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 16px;
  }
  .top h3 {
    margin-bottom: 0;
  }
  .report {
    margin-top: 4px;
  }
  .support {
    margin: 0;
    padding: 8px 10px;
    border-left: 3px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, var(--panel));
    font-size: 0.85rem;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
    font-size: 1.3rem;
  }
  p {
    margin: 0;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 16px;
    margin: 10px 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  a {
    color: var(--accent);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.8rem;
  }
  .updates {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 6px;
    font-size: 0.85rem;
  }
  .bad {
    color: var(--bad);
  }
  .notes {
    white-space: pre-line;
    max-height: 8em;
    overflow: auto;
    color: var(--muted);
  }
  label.check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .diag {
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }
  .diag p {
    margin: 4px 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
