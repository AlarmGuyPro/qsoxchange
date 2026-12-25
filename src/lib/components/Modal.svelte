<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onclose,
    children,
    footer,
    wide = false,
    huge = false,
    inline = false,
    top = false,
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    wide?: boolean;
    /** Nearly the whole window: for a picture (the log time-lapse). */
    huge?: boolean;
    /** Shown in place, inside another window (a tab of Settings): no frame, title or backdrop, and Escape is left to
     * the window it's in. */
    inline?: boolean;
    /** Above any other window that's open: for a question that can come at any time (a field computer asking to pair). */
    top?: boolean;
  } = $props();

  /** How far the window has been dragged from the middle, by its title. */
  let at = $state({ x: 0, y: 0 });
  let box = $state<HTMLElement>();
  function drag(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    e.preventDefault();
    const head = e.currentTarget as HTMLElement;
    head.setPointerCapture(e.pointerId);
    const start = { x: e.clientX - at.x, y: e.clientY - at.y };
    const r = box?.getBoundingClientRect();
    // The middle's limits: the title stays on screen, so it can be caught again.
    const room = r ? { x: (innerWidth - 80) / 2 + r.width / 2, up: (innerHeight - r.height) / 2, down: innerHeight / 2 + r.height / 2 - 40 } : null;
    const move = (m: PointerEvent) => {
      let x = m.clientX - start.x;
      let y = m.clientY - start.y;
      if (room) {
        x = Math.max(-room.x, Math.min(room.x, x));
        y = Math.max(-room.up, Math.min(room.down, y));
      }
      at = { x, y };
    };
    const up = () => {
      head.removeEventListener("pointermove", move);
      head.removeEventListener("pointerup", up);
      head.removeEventListener("pointercancel", up);
    };
    head.addEventListener("pointermove", move);
    head.addEventListener("pointerup", up);
    head.addEventListener("pointercancel", up);
  }

  function onkeydown(e: KeyboardEvent) {
    if (inline) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window {onkeydown} />

{#if inline}
  <div class="inline" role="group" aria-label={title}>
    {@render children()}
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  </div>
{:else}
  <div class="backdrop" class:top>
    <div class="modal" class:wide class:huge role="dialog" aria-modal="true" aria-label={title} bind:this={box} style:translate="{at.x}px {at.y}px">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <header onpointerdown={drag} ondblclick={() => (at = { x: 0, y: 0 })} title="Drag to move; double-click to centre">
        <h2>{title}</h2>
        <button class="icon" onclick={onclose} aria-label="Close">×</button>
      </header>
      <div class="body">
        {@render children()}
      </div>
      {#if footer}
        <footer>{@render footer()}</footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .inline footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.55);
    display: grid;
    place-items: center;
    z-index: 10;
  }
  .backdrop.top {
    z-index: 20;
  }
  .modal {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    width: min(560px, 94vw);
    max-height: 90vh;
    display: flex;
    flex-direction: column;
    box-shadow: 0 10px 40px rgb(0 0 0 / 0.5);
  }
  .modal.wide {
    width: min(900px, 94vw);
  }
  .modal.huge {
    width: min(1340px, 96vw);
    max-height: 96vh;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 16px;
    background: var(--panel-2);
    cursor: move;
    user-select: none;
    border-bottom: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
  }
  h2 {
    margin: 0;
    font-size: 0.95rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--label);
  }
  .body {
    padding: 16px;
    overflow: auto;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
  }
</style>
