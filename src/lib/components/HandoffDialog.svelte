<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, errorText, type HandoffPreview, type LogInfo, type LogView } from "$lib/api";

  let {
    path,
    preview,
    logs,
    onview,
    onopenlog,
    onclose,
  }: {
    /** The hand-off file, already checked. */
    path: string;
    preview: HandoffPreview;
    /** The logs here, to choose from the first time. */
    logs: LogInfo[];
    /** The open log's new view, when the contacts went into it. */
    onview: (view: LogView) => void;
    /** Open the log the contacts went into. */
    onopenlog: (id: number) => void;
    onclose: () => void;
  } = $props();

  /** Where a first hand-off goes: "new", or a log's id. */
  let target = $state<"new" | number>("new");
  let busy = $state(false);
  let error = $state("");
  let done = $state<{ log_id: number; added: number; repeats: number; open: boolean } | null>(null);

  async function take() {
    busy = true;
    error = "";
    try {
      const into = preview.log_id != null ? null : target === "new" ? { kind: "new_log" as const } : { kind: "log" as const, id: target };
      const r = await api.handoffReceive(path, into);
      if (r.view) onview(r.view);
      done = { log_id: r.log_id, added: r.added, repeats: r.repeats, open: !!r.view };
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const count = (n: number) => (n === 1 ? "1 contact" : `${n.toLocaleString()} contacts`);
</script>

<Modal title="Take a hand-off" {onclose}>
  <div class="handoff">
    {#if done}
      <p class="ok">
        Added {count(done.added)}{done.repeats ? `; ${done.repeats.toLocaleString()} ${done.repeats === 1 ? "was" : "were"} here already` : ""}.
      </p>
    {:else}
      <p><strong>{count(preview.contacts)}</strong> from <strong>{preview.device_name}</strong>, its log “{preview.log_name}”.</p>
      {#if preview.log_id != null}
        <p class="muted">They go into “{preview.log_name_here}”, as before. Any already here are skipped.</p>
      {:else}
        <label>
          Put them in
          <select bind:value={target}>
            <option value="new">A new log, “{preview.log_name}”</option>
            {#each logs as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
          </select>
        </label>
        <p class="muted small">Next time this log's contacts go there without asking.</p>
      {/if}
    {/if}
    {#if error}<p class="bad">{error}</p>{/if}
  </div>
  {#snippet footer()}
    {#if done}
      {#if !done.open}<button onclick={() => onopenlog(done!.log_id)}>Open that log</button>{/if}
      <button class="primary" onclick={onclose}>Close</button>
    {:else}
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" onclick={take} disabled={busy}>Take them</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .handoff {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(440px, 85vw);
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
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.8rem;
    color: var(--label);
  }
</style>
