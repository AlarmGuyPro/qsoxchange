<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import { errorText } from "$lib/api";
  import { join } from "$lib/remote.svelte";

  let {
    myCall,
    onjoined,
    onclose,
  }: {
    /** Your callsign, to start with: who you'll be on the shared log. */
    myCall: string;
    onjoined: () => void;
    onclose: () => void;
  } = $props();

  const KEY = "qsoxchange.joinAddress";
  const read = () => {
    try {
      return localStorage.getItem(KEY) ?? "";
    } catch {
      return "";
    }
  };
  let address = $state(read());
  let operator = $state(untrack(() => myCall));
  let pass = $state("");
  let error = $state("");
  let busy = $state(false);

  async function connect() {
    busy = true;
    error = "";
    try {
      await join(address, pass, operator);
      try {
        localStorage.setItem(KEY, address.trim());
      } catch {
        // Not remembered.
      }
      onjoined();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Join a shared log" {onclose}>
  <div class="join">
    <p class="muted">
      Join the log another computer is sharing. Your contacts go into its log, and you see everyone's. Your radio, keyer and cluster stay
      on this computer.
    </p>
    <label>
      The host's address (shown in its Share window)
      <input class="mono" bind:value={address} placeholder="192.168.1.20:7373" autocomplete="off" spellcheck="false" />
    </label>
    <label>
      Passphrase
      <input type="password" bind:value={pass} autocomplete="off" />
    </label>
    <label>
      Your callsign on this log
      <input class="mono" bind:value={operator} oninput={() => (operator = operator.toUpperCase())} autocomplete="off" spellcheck="false" />
    </label>
    {#if error}<p class="bad">{error}</p>{/if}
    <p class="muted note">
      The connection isn't encrypted, the passphrase included, so join over a network you trust (the shack's, or a VPN such as
      Tailscale), not across the open internet.
    </p>
  </div>
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" onclick={connect} disabled={busy || !address.trim() || !pass || operator.trim().length < 3}>
      {busy ? "Joining…" : "Join"}
    </button>
  {/snippet}
</Modal>

<style>
  .note {
    font-size: 0.8rem;
  }
  .join {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: min(460px, 85vw);
  }
  p {
    margin: 2px 0;
    font-size: 0.9rem;
  }
  .muted {
    color: var(--muted);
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
