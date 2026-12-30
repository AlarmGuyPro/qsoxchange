<script lang="ts">
  /** The storm warning's buttons: an antenna (a mast with its waves), or power (the on/off sign). */
  let { kind, size = 14 }: { kind: "antenna" | "power"; size?: number } = $props();
</script>

<svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true">
  {#if kind === "antenna"}
    <path d="M8 6.5V15M5.5 15h5M8 6.5 5.5 15M8 6.5l2.5 8.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    <path d="M5.2 3.8a4 4 0 0 0 0 5.4M10.8 3.8a4 4 0 0 1 0 5.4M3.2 2a6.6 6.6 0 0 0 0 9M12.8 2a6.6 6.6 0 0 1 0 9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
    <circle cx="8" cy="6.5" r="1.1" fill="currentColor" />
  {:else}
    <path d="M8 1.8v6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    <path d="M4.6 4.2a5.2 5.2 0 1 0 6.8 0" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
  {/if}
</svg>

<style>
  svg {
    flex: none;
    vertical-align: -2px;
  }
</style>
