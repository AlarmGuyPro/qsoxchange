<script lang="ts">
  // Keep a HUD window on top of every other (on by default), or let it go behind.
  import { getCurrentWindow } from "@tauri-apps/api/window";

  let pinned = $state(true);
  async function toggle() {
    pinned = !pinned;
    await getCurrentWindow().setAlwaysOnTop(pinned).catch(() => (pinned = !pinned));
  }
</script>

<button class="pin" class:on={pinned} onclick={toggle} title={pinned ? "On top of every other window: click to let it go behind" : "Keep it on top of every other window"} aria-pressed={pinned}>📌</button>

<style>
  .pin {
    border: none;
    background: none;
    padding: 0 2px;
    font-size: 0.8rem;
    opacity: 0.45;
    cursor: pointer;
  }
  .pin.on {
    opacity: 1;
  }
</style>
