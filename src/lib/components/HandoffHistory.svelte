<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, errorText, HANDOFF_RECEIVED_EVENT, type HandoffHistoryEntry } from "$lib/api";

  /** Every hand-off sent from or received on this computer, newest first. */
  let entries = $state<HandoffHistoryEntry[] | null>(null);
  let error = $state("");

  function load() {
    api.handoffHistory().then((h) => (entries = h)).catch((e) => (error = errorText(e)));
  }

  onMount(() => {
    load();
    const unlisten = listen(HANDOFF_RECEIVED_EVENT, load);
    return () => {
      unlisten.then((f) => f());
    };
  });

  const when = (iso: string) =>
    new Date(iso).toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

  function result(e: HandoffHistoryEntry): string {
    if (e.problem) return e.problem;
    if (e.added == null) return e.contacts == null ? "" : `${e.contacts.toLocaleString()} in the file`;
    if (e.added === 0) return `Nothing new (${(e.repeats ?? 0).toLocaleString()} already there)`;
    return `${e.added.toLocaleString()} new${e.repeats ? `, ${e.repeats.toLocaleString()} already there` : ""}`;
  }

  /** Exported for a copy elsewhere (a spreadsheet, a note to a helper). */
  function asText(): string {
    const rows = (entries ?? []).map((e) =>
      [e.at, e.sent ? "Sent" : "Received", e.network ? "Network" : "File", e.other, e.log_name, result(e)].join("\t"),
    );
    return ["When (UTC)\tWhat\tHow\tOther computer\tLog\tResult", ...rows].join("\n");
  }

  let copied = $state(false);
  async function copy() {
    await navigator.clipboard.writeText(asText());
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<div class="history">
  {#if error}
    <p class="bad">{error}</p>
  {:else if entries && entries.length === 0}
    <p class="muted small">Nothing sent or received yet.</p>
  {:else if entries}
    <div class="scroll">
      <table>
        <thead>
          <tr><th>When</th><th></th><th>Other computer</th><th>Log</th><th>Result</th></tr>
        </thead>
        <tbody>
          {#each entries as e, i (i)}
            <tr class:bad={!!e.problem}>
              <td class="nowrap">{when(e.at)}</td>
              <td class="nowrap">{e.sent ? "Sent" : "Received"} <span class="muted">by {e.network ? "network" : "file"}</span></td>
              <td>{e.other || "—"}</td>
              <td>{e.log_name}</td>
              <td>{result(e)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="row">
      <button class="small" onclick={load}>Refresh</button>
      <button class="small" onclick={copy}>{copied ? "Copied" : "Copy as text"}</button>
    </div>
  {/if}
</div>

<style>
  .history {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .scroll {
    max-height: 260px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  table {
    border-collapse: collapse;
    width: 100%;
    font-size: 0.78rem;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--panel);
    text-align: left;
    color: var(--label);
    font-weight: 600;
  }
  th,
  td {
    padding: 3px 6px;
    border-bottom: 1px solid var(--border);
    vertical-align: top;
  }
  .nowrap {
    white-space: nowrap;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
  }
  tr.bad td:last-child,
  .bad {
    color: var(--bad);
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    gap: 6px;
  }
</style>
