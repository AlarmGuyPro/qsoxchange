<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Modal from "./Modal.svelte";
  import { api, errorText, type LogView, type ParkInfo } from "$lib/api";
  import { isAusParks, isWwff, parkRefs } from "$lib/exchange";
  import { nextSunTimes } from "$lib/sun";
  import { parkData } from "$lib/parks.svelte";

  /** Before heading out: what's ready for the field (the parks' details and map kept, the park lists fresh, your
   * call set), and an alert to post. Neither POTA nor ParksnPeaks takes an alert from another program, so the
   * alert is copied, and their pages opened, to paste it in. */
  let { view, onclose }: { view: LogView; onclose: () => void } = $props();

  let refs = $derived(parkRefs(view.setup.sent_number));
  let infos = $state<(ParkInfo | null)[]>([]);
  let maps = $state(0);
  let lists = $state<{ count: number; updated: string | null } | null>(null);
  let busy = $state(false);
  let note = $state("");

  async function check() {
    infos = await api.parkLookup(refs).catch(() => []);
    let n = 0;
    for (const r of refs) if (await api.parkMap(r).catch(() => null)) n++;
    maps = n;
    lists = await api.potaListStatus().catch(() => null);
  }
  onMount(() => {
    check();
  });

  /** Look the parks up, keep their maps, and fetch the park lists: what the field needs, while there's internet. */
  async function prepare() {
    busy = true;
    note = "";
    try {
      const got = await api.parkPrepare([...refs]);
      const failed = got.filter((r) => r.error).map((r) => r.error);
      await api.potaListDownload().catch((e) => failed.push(errorText(e)));
      parkData.version++;
      note = failed.length ? failed.join("; ") : "Ready: everything is kept on this computer for the field.";
      await check();
    } finally {
      busy = false;
    }
  }

  const weekOld = (iso: string | null) => !iso || Date.now() - new Date(iso).getTime() > 7 * 86_400_000;
  let place = $derived(infos.find((i) => i?.latitude != null));
  let items = $derived([
    { ok: !!view.setup.station.callsign.trim(), text: "Your callsign is set", fix: "in the log setup" },
    { ok: refs.length > 0, text: `Your park${refs.length > 1 ? "s are" : " is"} set: ${refs.join(", ") || "none"}`, fix: "in the log setup" },
    { ok: refs.length > 0 && infos.length === refs.length && infos.every(Boolean), text: "Each park's name and place is kept for offline", fix: "Get ready, below" },
    { ok: refs.length > 0 && maps > 0, text: "The park's map is kept for offline", fix: "Get ready, below" },
    {
      ok: !!lists?.count && !weekOld(lists.updated),
      text: `The park lists (POTA and VKFF) are here and recent${lists?.count ? `: ${lists.count.toLocaleString()} parks` : ""}`,
      fix: "Get ready, below",
    },
  ]);

  // The alert: when, where and on what.
  let date = $state(new Date(Date.now() + 86_400_000).toISOString().slice(0, 10));
  let time = $state("00:00");
  let bands = $state("40m 20m");
  let modes = $state("SSB CW");
  let comment = $state("");
  let alertText = $derived(
    `${view.setup.station.callsign.toUpperCase()} activating ${refs.join(" / ")}${place?.name ? ` (${place.name})` : ""} on ${date} from ${time} UTC, ${bands} ${modes}${comment.trim() ? `. ${comment.trim()}` : ""}`,
  );
  let copied = $state("");
  async function copyAlert(open: string) {
    try {
      await navigator.clipboard.writeText(alertText);
      copied = "Copied: paste it into the page that opened";
    } catch (e) {
      copied = `Couldn't copy: ${errorText(e)}`;
    }
    openUrl(open);
  }
  let sun = $derived(place?.latitude != null ? nextSunTimes(place.latitude, place.longitude!, new Date(`${date}T00:00:00Z`)) : null);
</script>

<Modal title="Before you go" {onclose} wide>
  <h4>Ready for the field</h4>
  <ul class="checks">
    {#each items as it (it.text)}
      <li class:ok={it.ok}><span class="mark">{it.ok ? "✓" : "✗"}</span> {it.text}{#if !it.ok}<span class="muted"> — {it.fix}</span>{/if}</li>
    {/each}
  </ul>
  <div class="row">
    <button class="primary" onclick={prepare} disabled={busy || !refs.length}>{busy ? "Getting ready…" : "Get ready"}</button>
    <span class="muted small">Needs the internet: looks the parks up, keeps their maps, and fetches the park lists.</span>
  </div>
  {#if note}<p class="small">{note}</p>{/if}

  <h4>Alert</h4>
  <p class="muted small">
    Let hunters know you're coming. POTA, ParksnPeaks and AUSParks take alerts only on their own pages: this copies the
    alert and opens the page, to paste it in.
  </p>
  <div class="grid">
    <label>Date (UTC) <input type="date" bind:value={date} /></label>
    <label>From (UTC) <input type="time" bind:value={time} /></label>
    <label>Bands <input bind:value={bands} /></label>
    <label>Modes <input bind:value={modes} /></label>
  </div>
  <label class="wide">Comment <input bind:value={comment} placeholder="e.g. QRP, two-fer, about 2 hours" /></label>
  <p class="alert mono">{alertText}</p>
  {#if sun?.rise || sun?.set}
    <p class="muted small">
      That day at the park: sunrise {sun.rise?.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) ?? "—"}, sunset
      {sun.set?.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) ?? "—"} (this computer's time).
    </p>
  {/if}
  <div class="row">
    {#if refs.some((r) => !isWwff(r) && !isAusParks(r))}<button onclick={() => copyAlert("https://pota.app/")}>Copy, and open POTA</button>{/if}
    {#if refs.some(isAusParks)}<button onclick={() => copyAlert("https://ausparks.com/upcoming-activations.php")}>Copy, and open AUSParks</button>{/if}
    {#if refs.some(isWwff)}<button onclick={() => copyAlert("https://parksnpeaks.org/")}>Copy, and open ParksnPeaks</button>{/if}
    {#if copied}<span class="muted small">{copied}</span>{/if}
  </div>
  {#snippet footer()}
    <button onclick={onclose}>Close</button>
  {/snippet}
</Modal>

<style>
  h4 {
    margin: 12px 0 4px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .checks {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 0.88rem;
  }
  .checks li {
    padding: 2px 0;
  }
  .mark {
    display: inline-block;
    width: 1.2em;
    color: var(--bad);
    font-weight: 700;
  }
  .checks li.ok .mark {
    color: var(--ok);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    flex-wrap: wrap;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.8rem;
  }
  label.wide {
    margin-top: 6px;
  }
  .alert {
    margin: 8px 0 0;
    padding: 8px;
    border-radius: var(--radius);
    background: var(--panel-2);
    font-size: 0.85rem;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 0.8rem;
    margin: 4px 0 0;
  }
</style>
