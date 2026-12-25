<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText, type ConnectionStep } from "$lib/api";
  import FirewallHelp from "./FirewallHelp.svelte";

  /** Checks, step by step, that this field computer can reach the main logger at `address` (or the paired one). */
  let { address = "" }: { address?: string } = $props();

  let steps = $state<ConnectionStep[] | null>(null);
  let running = $state(false);
  let error = $state("");

  async function run() {
    running = true;
    error = "";
    steps = null;
    try {
      steps = await api.handoffCheck(address || null);
    } catch (e) {
      error = errorText(e);
    } finally {
      running = false;
    }
  }

  onMount(run);

  const failed = $derived(steps?.some((s) => s.ok === false) ?? false);
  /** The address and port checked, for the firewall help. */
  const target = $derived.by(() => {
    const a = (address || "").trim();
    const m = /^(.*?)(?::(\d+))?$/.exec(a.startsWith("[") ? a : a);
    const port = m?.[2] ? Number(m[2]) : 7374;
    return { host: m?.[1] ?? "", port };
  });
</script>

<div class="check">
  {#if running}
    <p class="muted">Checking…</p>
  {/if}
  {#if steps}
    <ol class="steps">
      {#each steps as s, i (i)}
        <li class:ok={s.ok === true} class:bad={s.ok === false}>
          <span class="mark">{s.ok === true ? "✓" : s.ok === false ? "✗" : "•"}</span>
          <span><strong>{s.step}</strong><br /><span class="small">{s.detail}</span></span>
        </li>
      {/each}
    </ol>
  {/if}
  {#if error}<p class="bad">{error}</p>{/if}
  <div class="row">
    <button onclick={run} disabled={running}>{running ? "Checking…" : "Check again"}</button>
  </div>
  <details open={failed}>
    <summary class="small">Firewall help</summary>
    <FirewallHelp port={target.port} address={target.host} />
  </details>
</div>

<style>
  .check {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  p {
    margin: 0;
    font-size: 0.85rem;
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.85rem;
  }
  .steps li {
    display: flex;
    gap: 8px;
  }
  .mark {
    width: 1.2em;
    flex: none;
    text-align: center;
    color: var(--muted);
  }
  li.ok .mark {
    color: var(--ok);
  }
  li.bad .mark,
  li.bad strong,
  .bad {
    color: var(--bad);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
    color: var(--muted);
  }
  li.bad .small {
    color: inherit;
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
  .row {
    display: flex;
    gap: 6px;
  }
</style>
