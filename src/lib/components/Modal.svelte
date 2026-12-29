<script lang="ts">
  import type { Snippet } from "svelte";
  import { isMobile } from "$lib/platform";
  import { onBack } from "$lib/backstack";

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
    /** Above any other window that's open: for a question that can come at any time (a field logger asking to pair). */
    top?: boolean;
  } = $props();

  /** How far the window has been dragged from the middle, by its title. */
  let at = $state({ x: 0, y: 0 });
  let box = $state<HTMLElement>();
  function drag(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    // A phone's window fills the screen: nowhere to move it to. (A computer's narrow window still moves its dialogs.)
    if (isMobile && matchMedia("(max-width: 700px)").matches) return;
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

  // A phone's Back closes the window, as Escape does on a computer (not the app).
  $effect(() => {
    if (inline) return;
    return onBack(() => onclose());
  });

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
  <div class="backdrop" class:top class:mobile={isMobile}>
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

  /* A phone: the window is the whole screen, below the status bar and above the gesture bar, with buttons and boxes
   * big enough for a thumb. A phone's only (.mobile): a computer's window made narrow keeps its dialogs as windows,
   * to be moved, with a computer's buttons. A tablet, wider, keeps them as windows too. */
  @media (max-width: 700px) {
    .backdrop.mobile {
      display: flex;
      place-items: stretch;
    }
    .mobile .modal,
    .mobile .modal.wide,
    .mobile .modal.huge {
      flex: 1;
      width: 100%;
      min-height: 0;
      max-height: none;
      border: none;
      border-radius: 0;
      box-shadow: none;
      translate: none !important;
      padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left);
      box-sizing: border-box;
    }
    .mobile .modal {
      padding-top: max(env(safe-area-inset-top), 28px);
    }
    .mobile header {
      cursor: default;
      padding: 6px 6px 6px 16px;
    }
    .mobile header .icon {
      min-width: 48px;
      min-height: 48px;
      font-size: 1.5rem;
    }
    .mobile .body {
      flex: 1;
      min-height: 0;
      padding: 14px;
      /* A file's full path (an Android one is long, with nowhere to break) wraps rather than widening the window. */
      overflow-wrap: anywhere;
    }
    .mobile footer {
      flex-wrap: wrap;
      padding: 10px 14px max(env(safe-area-inset-bottom), 12px);
    }
    .mobile footer {
      padding-bottom: max(env(safe-area-inset-bottom), 18px);
    }
    .mobile footer :global(button) {
      min-height: 48px;
      padding: 0 18px;
      font-size: 1rem;
    }
    .mobile .body :global(input:not([type="checkbox"]):not([type="radio"])),
    .mobile .body :global(select) {
      min-height: 44px;
      font-size: 16px;
    }
  }
</style>
