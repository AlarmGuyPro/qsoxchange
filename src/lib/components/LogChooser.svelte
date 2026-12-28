<script lang="ts">
  import { isMobile } from "$lib/platform";
  import { onMount, tick } from "svelte";
  import type { ContestDef, LogInfo } from "$lib/api";

  let {
    logs,
    contests,
    database,
    current = null,
    offer = null,
    onopen,
    onnew,
    onimport,
    onoffer,
    onrename,
    ondelete,
    onpin,
    onchange,
  }: {
    logs: LogInfo[];
    contests: ContestDef[];
    /** The open database's path, shown so it's clear which one this is. */
    database: string;
    /** The log being worked on, marked in the list. */
    current?: number | null;
    /** A single-log file waiting to be imported, offered at the top. */
    offer?: string | null;
    onopen: (id: number) => void;
    onnew: () => void;
    onimport: () => void;
    onoffer?: () => void;
    onrename: (id: number, name: string) => Promise<void> | void;
    ondelete: (id: number) => Promise<void> | void;
    /** Pin a log to the top of the list, or unpin it. */
    onpin?: (id: number, pinned: boolean) => Promise<void> | void;
    /** Choose a different database. */
    onchange?: () => void;
  } = $props();

  let root = $state<HTMLElement>();
  let searchBox = $state<HTMLInputElement>();
  /** What's typed in the search box: logs are shown if every word is in their name, contest, station or date. */
  let query = $state("");

  // The keyboard works as soon as the list is up: type to search, the arrows choose, Enter opens.
  onMount(() => (searchBox ?? root)?.focus({ preventScroll: true }));

  const contestName = (id: string) => contests.find((c) => c.id === id)?.name ?? id;
  const when = (l: LogInfo) => new Date(l.opened ?? l.created).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

  let shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return logs;
    return logs.filter((l) => {
      const text = `${l.name} ${contestName(l.contest_id)} ${l.station} ${when(l)} ${l.qsos}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
  });

  // The most recently used log is ready to open: Enter takes it.
  let picked = $state<number | null>(null);
  let selected = $derived(shown.some((l) => l.id === picked) ? picked : (shown[0]?.id ?? null));

  let renaming = $state<{ id: number; text: string } | null>(null);
  let renameInput = $state<HTMLInputElement>();
  /** Delete asks first: the log it's waiting on. */
  let armed = $state<number | null>(null);
  let armTimer: ReturnType<typeof setTimeout> | undefined;

  const file = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const folder = (p: string) => p.split(/[\\/]/).slice(0, -1).join("/");

  async function startRename(l: LogInfo) {
    renaming = { id: l.id, text: l.name };
    await tick();
    renameInput?.focus();
    renameInput?.select();
  }

  async function finishRename() {
    const r = renaming;
    renaming = null;
    const old = logs.find((l) => l.id === r?.id);
    if (r && r.text.trim() && r.text.trim() !== old?.name) await onrename(r.id, r.text);
  }

  function askDelete(l: LogInfo) {
    if (armed !== l.id) {
      armed = l.id;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    clearTimeout(armTimer);
    ondelete(l.id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (renaming || e.ctrlKey || e.metaKey || e.altKey) return;
    const i = shown.findIndex((l) => l.id === selected);
    const inSearch = e.target === searchBox;
    if (e.key === "ArrowDown" && i < shown.length - 1) {
      e.preventDefault();
      picked = shown[i + 1].id;
    } else if (e.key === "ArrowUp" && i > 0) {
      e.preventDefault();
      picked = shown[i - 1].id;
    } else if (e.key === "Enter" && selected != null && (inSearch || !(e.target as HTMLElement).closest("button, input"))) {
      e.preventDefault();
      onopen(selected);
    } else if (e.key === "Escape" && inSearch && query) {
      // Clears the search; with nothing typed, Escape closes the window as usual.
      e.preventDefault();
      e.stopPropagation();
      query = "";
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div class="chooser" class:mobile={isMobile} role="group" tabindex="-1" aria-label="Your logs. Arrow keys choose one, Enter opens it." bind:this={root} {onkeydown}>
  {#if offer}
    <div class="offer">
      <span>
        <strong>{file(offer)}</strong> can be added to this database as a log. The file itself is left as it is.
      </span>
      <button class="primary" onclick={onoffer}>Import it</button>
    </div>
  {/if}

  {#if logs.length > 1}
    <input
      class="search"
      type="search"
      bind:this={searchBox}
      bind:value={query}
      placeholder="Search logs: name, contest, callsign, date…"
      aria-label="Search logs"
      autocomplete="off"
      spellcheck="false"
    />
  {/if}

  {#if logs.length && !shown.length}
    <p class="empty">No log matches “{query.trim()}”. <button class="link" onclick={() => (query = "")}>Show all {logs.length}</button></p>
  {:else if logs.length}
    <table>
      <thead>
        <tr><th>Log</th><th>Type</th><th>Station</th><th class="num">Contacts</th><th>Last used</th><th></th></tr>
      </thead>
      <tbody>
        {#each shown as l (l.id)}
          <tr
            class:sel={l.id === selected}
            class:open={l.id === current}
            class:pinned={!!l.pinned}
            onclick={() => (picked = l.id)}
            ondblclick={() => onopen(l.id)}
            title="Double-click or press Enter to open"
          >
            <td class="name">
              {#if renaming?.id === l.id}
                <input
                  bind:this={renameInput}
                  bind:value={renaming.text}
                  maxlength="80"
                  aria-label="Log name"
                  onblur={finishRename}
                  onclick={(e) => e.stopPropagation()}
                  ondblclick={(e) => e.stopPropagation()}
                  onkeydown={(e) => {
                    e.stopPropagation();
                    if (e.key === "Enter") finishRename();
                    else if (e.key === "Escape") renaming = null;
                  }}
                />
              {:else}
                {#if l.pinned}<span class="pin-mark" title="Pinned to the top">📌</span>{/if}{l.name}{#if l.id === current}<span class="now">open</span>{/if}
              {/if}
            </td>
            <td class="type">{contestName(l.contest_id)}</td>
            <td class="mono station">{l.station}</td>
            <td class="num count"><span class="on-phone before">Contacts</span>{l.qsos.toLocaleString()}</td>
            <td class="muted used">{when(l)}</td>
            <td class="acts">
              {#if onpin}
                <button
                  class="icon pin"
                  class:on={!!l.pinned}
                  title={l.pinned ? "Unpin: back to its place in the list" : "Pin to the top of the list"}
                  aria-label="{l.pinned ? 'Unpin' : 'Pin'} {l.name}"
                  aria-pressed={!!l.pinned}
                  onclick={(e) => (e.stopPropagation(), onpin(l.id, !l.pinned))}>📌</button
                >
              {/if}
              <button class="icon" title="Rename" aria-label="Rename {l.name}" onclick={(e) => (e.stopPropagation(), startRename(l))}>✎<span class="on-phone">Rename</span></button>
              <button
                class="icon del"
                class:armed={armed === l.id}
                title={armed === l.id ? "Click again to remove it from the list" : "Delete this log"}
                aria-label="Delete {l.name}"
                onclick={(e) => (e.stopPropagation(), askDelete(l))}
              >
                {#if armed === l.id}<span class="off-phone">Sure?</span><span class="on-phone">Tap again to delete “{l.name}”</span>{:else}✕<span class="on-phone">Delete</span>{/if}
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="empty">No logs in this database yet. Start one, or import a log file from before.</p>
  {/if}

  <div class="bar">
    <button class="primary" onclick={() => selected != null && onopen(selected)} disabled={selected == null}>Open log</button>
    <button onclick={onnew}>New log…</button>
    <button onclick={onimport} title="Add a .qsox or OpenVKCL log, or an ADIF file or database (.s3db) from N1MM+ (a log is made for each contest), to this database">Import log file…</button>
  </div>
  <p class="db muted" title={database}>
    Database: <strong>{file(database)}</strong> in {folder(database) || "its folder"}
    {#if onchange}<button class="link" onclick={onchange}>Open another…</button>{/if}
  </p>
</div>

<style>
  /* Pinned logs: a pin by the name, and a faint line under the last of them. */
  .pin-mark {
    margin-right: 6px;
    font-size: 0.8em;
  }
  tr.pinned + tr:not(.pinned) td {
    border-top: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  }
  .icon.pin {
    filter: grayscale(1);
    opacity: 0.45;
  }
  .icon.pin.on,
  .icon.pin:hover {
    filter: none;
    opacity: 1;
  }
  .search {
    width: 100%;
    box-sizing: border-box;
    font-size: 0.95rem;
    padding: 6px 10px;
  }
  .chooser {
    outline: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }
  th {
    text-align: left;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--label);
    padding: 4px 8px;
    border-bottom: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
  }
  td {
    padding: 6px 8px;
    border-top: 1px solid var(--border);
    white-space: nowrap;
  }
  .num {
    text-align: right;
  }
  tbody tr {
    cursor: default;
  }
  tbody tr:hover td {
    background: var(--hover);
  }
  tbody tr.sel td {
    background: color-mix(in srgb, var(--accent) 22%, var(--panel));
  }
  tbody tr.sel td:first-child {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .name {
    font-weight: 700;
    max-width: 26rem;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name input {
    width: 100%;
    font-size: 0.9rem;
    padding: 2px 4px;
  }
  .now {
    margin-left: 8px;
    padding: 0 6px;
    border: 1px solid var(--ok);
    border-radius: 8px;
    color: var(--ok);
    font-size: 0.7rem;
    font-weight: 600;
  }
  .muted {
    color: var(--muted);
  }
  .acts {
    text-align: right;
    width: 1%;
  }
  .icon {
    all: unset;
    cursor: pointer;
    padding: 1px 6px;
    border-radius: 3px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .icon:hover,
  .icon:focus-visible {
    background: var(--hover);
    color: var(--fg);
  }
  .icon.del.armed {
    background: var(--bad);
    color: #fff;
    font-weight: 700;
  }
  .empty {
    margin: 8px 0;
    color: var(--muted);
    text-align: center;
  }
  .bar {
    display: flex;
    justify-content: center;
    gap: 8px;
  }
  .offer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    font-size: 0.9rem;
  }
  .db {
    margin: 0;
    text-align: center;
    font-size: 0.8rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .link {
    all: unset;
    cursor: pointer;
    margin-left: 6px;
    color: var(--accent);
    text-decoration: underline;
  }
  .on-phone {
    display: none;
  }
  /* A phone (#70): each log a card, its whole name on its own line (wrapping), what it is under it, and its buttons
   * big enough for a thumb, rather than a table wider than the screen whose names were cut short and whose Delete was
   * off its edge. */
  @media (max-width: 700px) {
    .mobile thead {
      display: none;
    }
    .mobile table,
    .mobile tbody {
      display: block;
    }
    .mobile tbody tr {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      gap: 2px 10px;
      padding: 10px 8px;
      border-top: 1px solid var(--border);
    }
    .mobile td {
      display: block;
      padding: 0;
      border: none;
      background: none !important;
    }
    .mobile tbody tr.sel {
      background: color-mix(in srgb, var(--accent) 22%, var(--panel));
      box-shadow: inset 3px 0 0 var(--accent);
    }
    .mobile td.name {
      flex-basis: 100%;
      max-width: none;
      white-space: normal;
      overflow-wrap: anywhere;
      font-size: 1rem;
    }
    .mobile td.type,
    .mobile td.station,
    .mobile td.count,
    .mobile td.used {
      font-size: 0.85rem;
      color: var(--muted);
      text-align: left;
    }
    .mobile td.acts {
      flex-basis: 100%;
      display: flex;
      justify-content: flex-start;
      gap: 8px;
      margin-top: 6px;
      width: auto;
    }
    .mobile .icon {
      padding: 8px 12px;
      min-height: 24px;
      border: 1px solid var(--border);
      border-radius: 8px;
      font-size: 0.9rem;
    }
    .mobile .on-phone {
      display: inline;
      margin-left: 0.35em;
    }
    .mobile .on-phone.before {
      margin: 0 0.35em 0 0;
    }
    .mobile .off-phone {
      display: none;
    }
    /* The second tap's button says which log goes, in full: on a line of its own when the name is long. */
    .mobile .icon.del.armed {
      flex: 1 1 100%;
      white-space: normal;
      overflow-wrap: anywhere;
      text-align: left;
    }
    .mobile .icon.del.armed .on-phone {
      margin-left: 0;
    }
  }
</style>
