<script lang="ts">
  import "../app.css";
  // Apply the saved appearance before the first paint of the main page.
  import "$lib/theme.svelte";
  import "$lib/textsize.svelte";
  import PanelWindow from "$lib/components/PanelWindow.svelte";
  import type { PanelId } from "$lib/components/ScorePanel.svelte";

  let { children } = $props();
  // A popped-out panel's window opens the app with ?panel=<id>.
  const panel = new URLSearchParams(location.search).get("panel") as PanelId | "mission" | "hud" | "ophud" | null;

  /**
   * The web view's own menu (Back, Refresh, Print) means nothing in an app, and Refresh would reload it
   * mid-contact: it's kept only where it's useful, in a text box and on selected text (cut, copy, paste).
   * The app's own menus (the log, the spectrum, spots) open as before: they stop this one themselves.
   */
  function oncontextmenu(e: MouseEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, [contenteditable='true']")) return;
    if (window.getSelection()?.toString()) return;
    e.preventDefault();
  }
</script>

<svelte:window {oncontextmenu} />

{#if panel}
  <PanelWindow id={panel} />
{:else}
  {@render children()}
{/if}
