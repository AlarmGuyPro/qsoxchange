<script lang="ts">
  import { isMobile } from "$lib/platform";
  import { saveOnPhone, shareFile } from "$lib/phonefiles";
  import { onMount } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api, errorText, type LogView, type ParkInfo } from "$lib/api";
  import { isAusParks, isWwff, parkRefs } from "$lib/exchange";

  /** An activation's summary as a picture: the park's map, the parks, the day and the numbers, to save and share.
   * Drawn from what's kept on this computer, so it works offline. */
  let { view, day, onclose }: { view: LogView; /** The UTC day, YYYY-MM-DD. */ day: string; onclose: () => void } = $props();

  const W = 1200;
  const H = 630;
  let picture = $state("");
  let note = $state("");
  let canvas: HTMLCanvasElement | null = null;

  const loadImage = (src: string) =>
    new Promise<HTMLImageElement | null>((done) => {
      const img = new Image();
      img.onload = () => done(img);
      img.onerror = () => done(null);
      img.src = src;
    });

  async function draw() {
    const counted = view.qsos.filter((q) => !q.dupe && q.time.startsWith(day));
    const refs = parkRefs(view.setup.sent_number);
    const infos: (ParkInfo | null)[] = await api.parkLookup(refs).catch(() => []);
    const name = infos.find((i) => i?.name)?.name ?? "";
    const c = document.createElement("canvas");
    c.width = W;
    c.height = H;
    const g = c.getContext("2d")!;
    const css = getComputedStyle(document.documentElement);
    const color = (v: string, fallback: string) => css.getPropertyValue(v).trim() || fallback;
    const bg = color("--panel", "#15171c");
    const fg = color("--fg", "#e8e8e8");
    const muted = color("--muted", "#9aa0a6");
    const accent = color("--accent", "#ffa630");
    const ok = color("--ok", "#4caf50");
    g.fillStyle = bg;
    g.fillRect(0, 0, W, H);

    // The park's map, on the left: its 3 × 3 tiles, square, with the park marked.
    let map = null;
    for (const r of refs) if ((map = await api.parkMap(r).catch(() => null))) break;
    if (map) {
      const size = H / 3;
      for (const t of map.tiles) {
        const img = await loadImage(`data:image/png;base64,${t.png}`);
        if (img) g.drawImage(img, t.col * size, t.row * size, size, size);
      }
      const [x, y] = [map.x * H, map.y * H];
      g.beginPath();
      g.arc(x, y, 14, 0, Math.PI * 2);
      g.fillStyle = accent;
      g.fill();
      g.lineWidth = 4;
      g.strokeStyle = "#fff";
      g.stroke();
      g.fillStyle = "rgba(0,0,0,0.55)";
      g.fillRect(0, H - 26, H, 26);
      g.fillStyle = "#fff";
      g.font = "14px system-ui, sans-serif";
      g.fillText("© OpenStreetMap contributors", 10, H - 8);
    } else {
      g.fillStyle = color("--panel-2", "#1e2128");
      g.fillRect(0, 0, H, H);
    }

    // The words, on the right.
    const left = H + 48;
    let y = 80;
    const line = (text: string, font: string, fill: string, gap: number) => {
      g.font = font;
      g.fillStyle = fill;
      g.fillText(text, left, y, W - left - 40);
      y += gap;
    };
    line(view.setup.station.callsign.toUpperCase(), "bold 64px system-ui, sans-serif", fg, 56);
    line(refs.join("  ·  "), "bold 30px ui-monospace, monospace", accent, 40);
    if (name) line(name, "26px system-ui, sans-serif", fg, 38);
    line(new Date(`${day}T00:00:00Z`).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" }) + " (UTC)", "22px system-ui, sans-serif", muted, 56);

    const first = counted[0]?.time;
    const last = counted.at(-1)?.time;
    const mins = first && last ? Math.round((new Date(last).getTime() - new Date(first).getTime()) / 60_000) : 0;
    const p2p = counted.filter((q) => q.rcvd_exch.trim()).length;
    line(`${counted.length} contacts`, "bold 44px system-ui, sans-serif", fg, 46);
    const facts = [p2p ? `${p2p} park-to-park` : "", mins ? `${Math.floor(mins / 60)} h ${mins % 60} min on the air` : ""].filter(Boolean);
    if (facts.length) line(facts.join("  ·  "), "24px system-ui, sans-serif", muted, 40);
    const tally = (key: (q: (typeof counted)[number]) => string) => {
      const m = new Map<string, number>();
      for (const q of counted) m.set(key(q), (m.get(key(q)) ?? 0) + 1);
      return [...m].sort((a, b) => b[1] - a[1]).map(([k, n]) => `${k} ${n}`).join("  ");
    };
    if (counted.length) {
      line(tally((q) => q.band), "22px ui-monospace, monospace", fg, 34);
      line(tally((q) => q.mode), "22px ui-monospace, monospace", fg, 52);
    }
    // Each reference's result: POTA's ten in the day, WWFF's and AUSParks' toward their totals in this log.
    for (const r of refs) {
      const n = (isWwff(r) || isAusParks(r) ? view.qsos.filter((q) => !q.dupe) : counted).filter((q) => parkRefs(q.sent_exch).includes(r)).length;
      const needed = isWwff(r) ? (r.startsWith("VKFF-") ? 10 : 44) : 10;
      line(n >= needed ? `✓ ${r} activated` : `${r}: ${n} of ${needed}`, "bold 24px system-ui, sans-serif", n >= needed ? ok : muted, 34);
    }
    g.font = "16px system-ui, sans-serif";
    g.fillStyle = muted;
    g.fillText("Logged with QSOXchange", W - 210, H - 20);

    canvas = c;
    picture = c.toDataURL("image/png");
  }

  onMount(() => {
    draw().catch((e) => (note = errorText(e)));
  });

  /** The picture's PNG bytes, and its file name. */
  async function png(): Promise<{ bytes: number[]; name: string }> {
    const blob = await new Promise<Blob | null>((done) => canvas!.toBlob(done, "image/png"));
    if (!blob) throw new Error("The picture couldn't be made");
    const call = view.setup.station.callsign.toUpperCase().replace(/[/\\]/g, "-");
    return { bytes: Array.from(new Uint8Array(await blob.arrayBuffer())), name: `${call}-${parkRefs(view.setup.sent_number).join("-").replace(/[/\\]/g, "_")}-${day}.png` };
  }

  /** On a phone: saved where chosen in Android's Save as window, or to the share sheet (#75, #81). */
  async function onPhone(how: "save" | "share") {
    if (!canvas) return;
    try {
      const { bytes, name } = await png();
      if (how === "save") {
        const where = await saveOnPhone(name, "image/png", (p) => api.savePng(p, bytes));
        note = where ? `Saved to ${where}` : "Not saved";
      }
      else await shareFile(name, "Activation summary", (p) => api.savePng(p, bytes));
    } catch (e) {
      note = errorText(e);
    }
  }

  async function savePicture() {
    if (!canvas) return;
    try {
      const blob = await new Promise<Blob | null>((done) => canvas!.toBlob(done, "image/png"));
      if (!blob) throw new Error("The picture couldn't be made");
      const call = view.setup.station.callsign.toUpperCase().replace(/[/\\]/g, "-");
      const path = await save({
        title: "Save the activation's summary",
        defaultPath: `${call}-${parkRefs(view.setup.sent_number).join("-")}-${day}.png`,
        filters: [{ name: "PNG picture", extensions: ["png"] }],
      });
      if (!path) return;
      await api.savePng(path, Array.from(new Uint8Array(await blob.arrayBuffer())));
      note = "Saved";
    } catch (e) {
      note = errorText(e);
    }
  }
</script>

<Modal title="Activation summary" {onclose} wide>
  {#if picture}
    <img src={picture} alt="The activation's summary" />
  {:else}
    <p class="muted">Drawing…</p>
  {/if}
  {#if note}<p class="muted">{note}</p>{/if}
  {#snippet footer()}
    <button onclick={onclose}>Close</button>
    {#if isMobile}
      <button onclick={() => onPhone("share")} disabled={!picture}>Share…</button>
      <button class="primary" onclick={() => onPhone("save")} disabled={!picture}>Save to Downloads</button>
    {:else}
      <button class="primary" onclick={savePicture} disabled={!picture}>Save picture…</button>
    {/if}
  {/snippet}
</Modal>

<style>
  img {
    width: 100%;
    border-radius: var(--radius);
    border: 1px solid var(--border);
  }
  .muted {
    color: var(--muted);
  }
</style>
