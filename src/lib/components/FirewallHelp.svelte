<script lang="ts">
  /** How to let field computers through the main logger's firewall, for each system, with the port filled in. */
  let { port = 7374, address = "" }: { port?: number; address?: string } = $props();

  type System = "windows" | "mac" | "linux" | "router";
  const ua = navigator.userAgent;
  let shown = $state<System>(/Windows/.test(ua) ? "windows" : /Mac/.test(ua) ? "mac" : "linux");
  const tabs: [System, string][] = [
    ["windows", "Windows 10/11"],
    ["mac", "Mac"],
    ["linux", "Linux"],
    ["router", "Router or VLANs"],
  ];
  const at = $derived(address || "192.168.1.20");
  let copied = $state("");

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = text;
      setTimeout(() => (copied = ""), 1500);
    } catch {
      // Not allowed: they can select it.
    }
  }

  const winRule = $derived(
    `New-NetFirewallRule -DisplayName "QSOXchange field computers (TCP)" -Direction Inbound -Protocol TCP -LocalPort ${port} -Profile Private -Action Allow\n` +
      `New-NetFirewallRule -DisplayName "QSOXchange field computers (UDP)" -Direction Inbound -Protocol UDP -LocalPort ${port} -Profile Private -Action Allow`,
  );
  const ufw = $derived(`sudo ufw allow ${port}/tcp\nsudo ufw allow ${port}/udp`);
  const firewalld = $derived(`sudo firewall-cmd --permanent --add-port=${port}/tcp --add-port=${port}/udp\nsudo firewall-cmd --reload`);
</script>

{#snippet command(text: string)}
  <div class="cmd">
    <pre>{text}</pre>
    <button class="small" onclick={() => copy(text)}>{copied === text ? "Copied" : "Copy"}</button>
  </div>
{/snippet}

<div class="help">
  <p class="muted small">
    The main logger needs port <strong>{port}</strong> open for incoming TCP (pairing and sending) and UDP (Find my main logger only). The field
    computer needs nothing opened. Which computer is the main logger?
  </p>
  <div class="tabs" role="tablist">
    {#each tabs as [id, label] (id)}
      <button role="tab" class="small" class:on={shown === id} aria-selected={shown === id} onclick={() => (shown = id)}>{label}</button>
    {/each}
  </div>

  {#if shown === "windows"}
    <ol>
      <li>
        The first time you tick <em>Let my field computers pair and send here</em>, Windows asks about QSOXchange. Tick <strong>Private networks</strong> and
        press <strong>Allow access</strong>.
      </li>
      <li>
        Missed it? Start › type <strong>Allow an app through Windows Firewall</strong> › <strong>Change settings</strong>. Find QSOXchange and tick
        <strong>Private</strong>. Not in the list? <strong>Allow another app…</strong> and pick QSOXchange.exe (usually in
        <code>C:\Program Files\QSOXchange</code> or your user's <code>AppData\Local\QSOXchange</code>).
      </li>
      <li>
        Your network must be <strong>Private</strong>, not Public: Settings › Network &amp; internet › Wi-Fi or Ethernet › your network › Network
        profile type › <strong>Private</strong>.
      </li>
      <li>Or, in PowerShell run as administrator:</li>
    </ol>
    {@render command(winRule)}
    <p class="muted small">
      Norton, McAfee, Bitdefender, ESET and other security suites have a firewall of their own that replaces Windows': allow QSOXchange (or port {port})
      there instead.
    </p>
  {:else if shown === "mac"}
    <ol>
      <li>
        On the main logger: System Settings › Network › <strong>Firewall</strong>. If it's on, press <strong>Options…</strong> and set QSOXchange to
        <strong>Allow incoming connections</strong> (add it with + if it isn't listed). <em>Block all incoming connections</em> must be off.
      </li>
      <li>
        On a Mac either end: System Settings › Privacy &amp; Security › <strong>Local Network</strong> › turn QSOXchange on. Without it, macOS quietly
        stops QSOXchange reaching other computers at home ("no route to host").
      </li>
      <li>A new test build can make macOS ask again: say yes.</li>
    </ol>
  {:else if shown === "linux"}
    <p class="small">With ufw (Ubuntu, Mint, Debian):</p>
    {@render command(ufw)}
    <p class="small">With firewalld (Fedora, openSUSE, RHEL):</p>
    {@render command(firewalld)}
    <p class="muted small">To see that QSOXchange is listening:</p>
    {@render command(`ss -ltnup | grep ${port}`)}
  {:else}
    <ol>
      <li>
        Field computer and main logger on different networks (VLANs, guest Wi-Fi, separate zones)? The router must allow TCP and UDP port {port} from
        the field computer's network to the main logger's address, with return traffic allowed.
      </li>
      <li>Find my main logger can't see across networks, as routers don't pass broadcasts: type the main logger's address instead. It's remembered.</li>
      <li>Guest Wi-Fi usually keeps devices apart on purpose ("client isolation"): use your main network.</li>
      <li>Over the internet, use a VPN such as Tailscale and the main logger's VPN address. Don't forward port {port} on your router to the internet.</li>
    </ol>
  {/if}

  <p class="muted small">To test by hand from the field computer:</p>
  {@render command(/Windows/.test(ua) ? `Test-NetConnection ${at} -Port ${port}` : `nc -vz ${at} ${port}`)}
</div>

<style>
  .help {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  p,
  ol {
    margin: 0;
    font-size: 0.85rem;
  }
  ol {
    padding-left: 1.4em;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.78rem;
  }
  .tabs {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }
  .tabs button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .cmd {
    display: flex;
    gap: 6px;
    align-items: flex-start;
  }
  pre {
    flex: 1;
    margin: 0;
    padding: 6px 8px;
    background: var(--input-bg, rgb(0 0 0 / 0.25));
    border: 1px solid var(--border);
    border-radius: 4px;
    font-size: 0.75rem;
    white-space: pre-wrap;
    word-break: break-all;
    user-select: text;
  }
  code {
    font-size: 0.8rem;
  }
</style>
