<script lang="ts">
  // Report a problem or suggest an idea: written here, opened as a new GitHub issue in the browser with the version,
  // system, radio and open log filled in, and the diagnostics report on the clipboard to paste in.
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Modal from "./Modal.svelte";
  import { api, errorText } from "$lib/api";
  import { REPO, reportUrl, type Report } from "$lib/report";

  let { onclose }: { onclose: () => void } = $props();

  let kind = $state<Report["kind"]>("bug");
  let title = $state("");
  let what = $state("");
  let expected = $state("");
  let steps = $state("");
  let diagnostics = $state(true);
  let context = $state<[string, string][]>([]);
  let busy = $state(false);
  let said = $state("");
  let bad = $state(false);
  let opened = $state(false);

  onMount(async () => {
    context = await api.issueContext().catch(() => []);
  });

  const ready = $derived(title.trim() !== "" && what.trim() !== "");
  const withReport = $derived(kind === "bug" && diagnostics);

  async function submit() {
    busy = true;
    said = "";
    bad = false;
    try {
      if (withReport) await navigator.clipboard.writeText(await api.diagnostics());
      await openUrl(
        reportUrl({ kind, title, what, expected: kind === "bug" ? expected : undefined, steps, context, diagnostics: withReport }),
      );
      opened = true;
      said = withReport
        ? "Opened in your browser. The diagnostics report is on your clipboard: paste it in where the issue says, then Submit new issue there."
        : "Opened in your browser: check it over, then Submit new issue there.";
    } catch (e) {
      said = errorText(e);
      bad = true;
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Report a problem or suggest an idea" {onclose} wide>
  <div class="report">
    <div class="kinds" role="radiogroup" aria-label="What it is">
      <label><input type="radio" bind:group={kind} value="bug" /> Something's not working</label>
      <label><input type="radio" bind:group={kind} value="idea" /> An idea</label>
    </div>
    <label>
      Title
      <input bind:value={title} placeholder={kind === "bug" ? "e.g. The keyer sends nothing on F1 with a Flex" : "e.g. A gray line clock in the map"} />
    </label>
    <label>
      {kind === "bug" ? "What happened" : "The idea"}
      <textarea bind:value={what} rows="4" placeholder={kind === "bug" ? "What you did, and what QSOXchange did" : "What you'd like QSOXchange to do, and when you'd use it"}></textarea>
    </label>
    {#if kind === "bug"}
      <label>
        What you expected
        <textarea bind:value={expected} rows="2"></textarea>
      </label>
    {/if}
    <label>
      {kind === "bug" ? "How to make it happen" : "How you do it now"}
      <textarea bind:value={steps} rows="3" placeholder={kind === "bug" ? "The steps, if you can" : "Another program that does it, or how you get by without it"}></textarea>
    </label>
    {#if kind === "bug"}
      <label class="check">
        <input type="checkbox" bind:checked={diagnostics} />
        <span>Include the diagnostics report <span class="muted">(copied, to paste into the issue: passwords, keys and your address are left out; your callsign and grid are in it)</span></span>
      </label>
    {/if}
    {#if context.length}
      <div class="context">
        <span class="muted">Added to the issue:</span>
        {#each context as [k, v] (k)}<span><b>{k}</b> {v}</span>{/each}
      </div>
    {/if}
    <p class="muted small">
      It opens on GitHub in your browser, to check over and submit there (you need a free GitHub account). A screenshot can
      be dropped into it there. Nothing is sent until you submit it.
    </p>
    {#if said}<p class="small" class:bad>{said}</p>{/if}
  </div>

  {#snippet footer()}
    <button onclick={() => openUrl(`${REPO}/issues`)} title="The issues already open: yours may be there">Issues already open…</button>
    <button onclick={onclose}>{opened ? "Close" : "Cancel"}</button>
    <button class="primary" onclick={submit} disabled={!ready || busy}>{busy ? "Opening…" : "Open on GitHub"}</button>
  {/snippet}
</Modal>

<style>
  .report {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
  }
  .kinds label,
  .check {
    flex-direction: row;
    align-items: flex-start;
    gap: 8px;
  }
  textarea,
  input:not([type]) {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
  }
  .context {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 0.8rem;
    padding: 6px 8px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.8rem;
  }
  p {
    margin: 0;
  }
  .bad {
    color: var(--bad, #d33);
  }
</style>
