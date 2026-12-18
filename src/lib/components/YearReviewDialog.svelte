<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api, errorText, modeClass, type QsoRow } from "$lib/api";
  import { locatorToLatLon } from "$lib/contestinfo";

  let { qsos, locator, call, onclose }: { qsos: QsoRow[]; locator: string; call: string; onclose: () => void } = $props();

  const SIZE = 1080;
  const CARD_MS = 6500;
  const still = typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const home = untrack(() => locatorToLatLon(locator));

  /** The years in the log, newest first. */
  const years = untrack(() => [...new Set(qsos.filter((q) => !q.qtc).map((q) => new Date(q.time).getUTCFullYear()))].sort((a, b) => b - a));
  let year = $state(years[0] ?? new Date().getUTCFullYear());
  let coords = $state(new Map<number, [number, number]>());
  let canvas = $state<HTMLCanvasElement>();
  let card = $state(0);
  let cardAt = performance.now();
  let paused = $state(false);
  let note = $state("");
  let accent = "#ffa630";

  onMount(() => {
    accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || accent;
    api
      .dxccCoords()
      .then((list) => (coords = new Map(list.map(([d, la, lo]) => [d, [la, lo] as [number, number]]))))
      .catch(() => {});
    let raf = 0;
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      if (!paused && !still && now - cardAt > CARD_MS) next();
      draw(now);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  });

  const km = (a: { lat: number; lon: number }, b: { lat: number; lon: number }) => {
    const r = Math.PI / 180;
    const h = Math.sin(((b.lat - a.lat) * r) / 2) ** 2 + Math.cos(a.lat * r) * Math.cos(b.lat * r) * Math.sin(((b.lon - a.lon) * r) / 2) ** 2;
    return 2 * 6371 * Math.asin(Math.min(1, Math.sqrt(h)));
  };
  const where = (q: QsoRow) => {
    const g = q.rcvd_locator && /^[A-R]{2}\d\d/i.test(q.rcvd_locator) ? locatorToLatLon(q.rcvd_locator) : null;
    if (g) return g;
    const c = q.dxcc != null ? coords.get(q.dxcc) : undefined;
    return c ? { lat: c[0], lon: c[1] } : null;
  };

  /** Everything the cards show, for the year chosen. */
  let stats = $derived.by(() => {
    const all = qsos.filter((q) => !q.qtc);
    const mine = all.filter((q) => new Date(q.time).getUTCFullYear() === year);
    // Countries: worked this year, and new to the log this year.
    const firstYear = new Map<number, number>();
    const everCount = new Map<number, number>();
    for (const q of all) {
      if (q.dxcc == null) continue;
      const y = new Date(q.time).getUTCFullYear();
      if (!firstYear.has(q.dxcc) || y < firstYear.get(q.dxcc)!) firstYear.set(q.dxcc, y);
      everCount.set(q.dxcc, (everCount.get(q.dxcc) ?? 0) + 1);
    }
    const countryName = new Map<number, string>();
    const worked = new Set<number>();
    for (const q of mine) if (q.dxcc != null) {
      worked.add(q.dxcc);
      if (q.country) countryName.set(q.dxcc, q.country);
    }
    const fresh = [...worked].filter((d) => firstYear.get(d) === year).map((d) => countryName.get(d) ?? `DXCC ${d}`);
    // The furthest contact.
    let far: { q: QsoRow; km: number; at: { lat: number; lon: number } } | null = null;
    if (home) for (const q of mine) {
      const p = where(q);
      if (!p) continue;
      const d = km(home, p);
      if (!far || d > far.km) far = { q, km: d, at: p };
    }
    // The best day and the busiest hour of the day.
    const days = new Map<string, number>();
    const hours = Array(24).fill(0) as number[];
    const bands = new Map<string, number>();
    const modes = new Map<string, number>();
    for (const q of mine) {
      const t = new Date(q.time);
      const d = t.toISOString().slice(0, 10);
      days.set(d, (days.get(d) ?? 0) + 1);
      hours[t.getUTCHours()]++;
      bands.set(q.band, (bands.get(q.band) ?? 0) + 1);
      const m = { PH: "Phone", CW: "CW", DG: "Data" }[modeClass(q.mode)];
      modes.set(m, (modes.get(m) ?? 0) + 1);
    }
    const bestDay = [...days].sort((a, b) => b[1] - a[1])[0] ?? null;
    const hour = hours.indexOf(Math.max(...hours));
    const bandList = [...bands].sort((a, b) => b[1] - a[1]);
    const modeList = [...modes].sort((a, b) => b[1] - a[1]);
    // The rarest catch: worked this year, fewest contacts with it in the whole log.
    const rare = [...worked].sort((a, b) => (everCount.get(a) ?? 0) - (everCount.get(b) ?? 0))[0];
    const calls = new Set(mine.map((q) => q.call)).size;
    // The holidays: the year's first contact, and Christmas Day and New Year's Day (UTC).
    const first = mine.reduce<QsoRow | null>((a, q) => (!a || q.time < a.time ? q : a), null);
    const onDay = (month: number, day: number) => {
      const qs = mine.filter((q) => {
        const t = new Date(q.time);
        return t.getUTCMonth() === month && t.getUTCDate() === day;
      });
      return { count: qs.length, countries: new Set(qs.map((q) => q.dxcc).filter((d) => d != null)).size };
    };
    return {
      total: mine.length,
      calls,
      countries: worked.size,
      fresh,
      far,
      bestDay,
      hour,
      busyHour: hours[hour],
      bandList,
      modeList,
      rare: rare != null ? { name: countryName.get(rare) ?? `DXCC ${rare}`, times: everCount.get(rare) ?? 0 } : null,
      daysOn: days.size,
      first,
      christmas: onDay(11, 25),
      newYearsDay: onDay(0, 1),
    };
  });

  const CARDS = 8;
  function go(n: number) {
    card = Math.max(0, Math.min(CARDS - 1, n));
    cardAt = performance.now();
  }
  /** On to the next card; after the last, back to the first. */
  function next() {
    go(card >= CARDS - 1 ? 0 : card + 1);
  }
  $effect(() => {
    year;
    untrack(() => go(0));
  });

  // ── Drawing a card on the canvas (which is also what's saved) ─────────────────────

  const ease = (k: number) => 1 - (1 - Math.min(1, Math.max(0, k))) ** 3;
  const fmt = (n: number) => Math.round(n).toLocaleString("en-AU");

  function draw(now: number) {
    const c = canvas;
    if (!c) return;
    const g = c.getContext("2d")!;
    const k = still ? 1 : ease((now - cardAt) / 900);
    const st = stats;
    // The background: deep night with a glow of the accent.
    const bg = g.createRadialGradient(SIZE * 0.3, SIZE * 0.2, 50, SIZE / 2, SIZE / 2, SIZE * 0.85);
    bg.addColorStop(0, "#1b2330");
    bg.addColorStop(1, "#05070b");
    g.fillStyle = bg;
    g.fillRect(0, 0, SIZE, SIZE);
    // Stars, the same each time.
    let seed = 7;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    g.fillStyle = "#ffffff";
    for (let i = 0; i < 90; i++) {
      g.globalAlpha = 0.15 + rnd() * 0.5;
      g.fillRect(rnd() * SIZE, rnd() * SIZE, 2, 2);
    }
    g.globalAlpha = 1;

    // The stories' progress along the top.
    for (let i = 0; i < CARDS; i++) {
      const w = (SIZE - 80 - (CARDS - 1) * 10) / CARDS;
      const x = 40 + i * (w + 10);
      g.fillStyle = "rgba(255,255,255,0.18)";
      g.fillRect(x, 30, w, 6);
      const f = i < card ? 1 : i > card ? 0 : still || paused ? 1 : Math.min(1, (now - cardAt) / CARD_MS);
      g.fillStyle = "#ffffff";
      g.fillRect(x, 30, w * f, 6);
    }

    const text = (s: string, x: number, y: number, size: number, color = "#ffffff", weight = 700, align: CanvasTextAlign = "left") => {
      g.font = `${weight} ${size}px "Segoe UI", system-ui, sans-serif`;
      g.fillStyle = color;
      g.textAlign = align;
      g.fillText(s, x, y);
      g.textAlign = "left";
    };
    // Slides up and fades in.
    g.save();
    g.globalAlpha = k;
    g.translate(0, (1 - k) * 40);
    const label = (s: string) => text(s.toUpperCase(), 80, 190, 34, accent, 800);

    if (!st.total) {
      label(`${year}`);
      text("No contacts this year.", 80, 520, 64);
    } else if (card === 0) {
      label(`${call || "My station"} · ${year}`);
      text("on the air", 80, 260, 46, "#c9d1da", 500);
      text(fmt(st.total * k), 80, 560, 220, "#ffffff", 900);
      text("contacts", 90, 640, 56, accent, 700);
      text(`with ${fmt(st.calls)} different stations, over ${st.daysOn} days`, 90, 760, 38, "#c9d1da", 500);
    } else if (card === 1) {
      label("Countries");
      text(fmt(st.countries * k), 80, 480, 220, "#ffffff", 900);
      text("DXCC entities worked", 90, 560, 48, accent, 700);
      text(st.fresh.length ? `${st.fresh.length} of them new to the log:` : "None new to the log this year.", 90, 680, 40, "#c9d1da", 500);
      st.fresh.slice(0, 5).forEach((n, i) => text(`★ ${n}`, 110, 750 + i * 58, 40, "#ffffff", 600));
      if (st.fresh.length > 5) text(`and ${st.fresh.length - 5} more`, 110, 750 + 5 * 58, 34, "#8a95a1", 500);
    } else if (card === 2) {
      label("Furthest contact");
      if (st.far && home) {
        // A small world, with the path to it.
        const cx = SIZE / 2;
        const cy = 520;
        const R = 230;
        g.strokeStyle = "rgba(255,255,255,0.25)";
        g.lineWidth = 2;
        g.beginPath();
        g.arc(cx, cy, R, 0, 6.2832);
        g.stroke();
        const ang = (Math.PI * (st.far.km / 20015)) * k;
        g.strokeStyle = accent;
        g.lineWidth = 6;
        g.shadowColor = accent;
        g.shadowBlur = 18;
        g.beginPath();
        g.arc(cx, cy, R, -Math.PI / 2, -Math.PI / 2 + ang);
        g.stroke();
        g.shadowBlur = 0;
        g.fillStyle = "#ffffff";
        g.beginPath();
        g.arc(cx, cy - R, 10, 0, 6.2832);
        g.fill();
        g.beginPath();
        g.arc(cx + R * Math.sin(ang), cy - R * Math.cos(ang), 12, 0, 6.2832);
        g.fill();
        // Big, but shrunk to sit inside the circle (a long distance is wider than a short one).
        const dist = `${fmt(st.far.km * k)} km`;
        let dsize = 96;
        g.font = `900 ${dsize}px "Segoe UI", system-ui, sans-serif`;
        const widest = `${fmt(st.far.km)} km`;
        while (dsize > 40 && g.measureText(widest).width > R * 1.7) g.font = `900 ${(dsize -= 4)}px "Segoe UI", system-ui, sans-serif`;
        text(dist, cx, cy + dsize / 3, dsize, "#ffffff", 900, "center");
        text(st.far.q.call, cx, 860, 72, accent, 800, "center");
        text(`${st.far.q.country ?? ""} · ${st.far.q.band} · ${new Date(st.far.q.time).toLocaleDateString("en-AU", { day: "numeric", month: "long", timeZone: "UTC" })}`, cx, 930, 38, "#c9d1da", 500, "center");
      } else {
        text("Set your grid locator to measure it.", 80, 520, 48);
      }
    } else if (card === 3) {
      label("Busiest");
      if (st.bestDay) {
        text(new Date(st.bestDay[0]).toLocaleDateString("en-AU", { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" }), 80, 330, 56, "#ffffff", 700);
        text(fmt(st.bestDay[1] * k), 80, 560, 200, "#ffffff", 900);
        text("contacts in one day", 90, 640, 48, accent, 700);
      }
      text(`Your busiest hour: ${String(st.hour).padStart(2, "0")}:00 UTC`, 90, 790, 44, "#ffffff", 600);
      text(`${fmt(st.busyHour)} contacts across the year in that hour`, 90, 850, 36, "#c9d1da", 500);
    } else if (card === 4) {
      label("Favourite band");
      const top = st.bandList[0];
      text(top ? top[0] : "", 80, 400, 180, "#ffffff", 900);
      const max = top?.[1] ?? 1;
      st.bandList.slice(0, 6).forEach(([b, n], i) => {
        const yy = 500 + i * 70;
        text(b, 80, yy + 34, 36, "#c9d1da", 600);
        g.fillStyle = i === 0 ? accent : "rgba(255,255,255,0.35)";
        g.fillRect(230, yy, (SIZE - 420) * (n / max) * k, 44);
        text(fmt(n), 240 + (SIZE - 420) * (n / max) * k, yy + 34, 30, "#c9d1da", 500);
      });
      text(st.modeList.map(([m, n]) => `${m} ${Math.round((n / st.total) * 100)}%`).join("  ·  "), 80, 1000, 38, "#ffffff", 600);
    } else if (card === 5) {
      label("Rarest catch");
      if (st.rare) {
        text("The country you've worked least,", 80, 300, 44, "#c9d1da", 500);
        text("in the whole log:", 80, 360, 44, "#c9d1da", 500);
        const size = st.rare.name.length > 16 ? 84 : 120;
        text(st.rare.name, 80, 560, size, "#ffffff", 900);
        text(st.rare.times === 1 ? "worked just once" : `worked only ${st.rare.times} times`, 90, 660, 52, accent, 700);
      }
    } else if (card === 6) {
      label("The holidays");
      if (st.first) {
        const t = new Date(st.first.time);
        text(`Your first contact of ${year}`, 80, 290, 44, "#c9d1da", 500);
        text(st.first.call, 80, 420, st.first.call.length > 9 ? 110 : 140, "#ffffff", 900);
        text(`${t.toLocaleDateString("en-AU", { day: "numeric", month: "long", timeZone: "UTC" })}, ${t.toISOString().slice(11, 16)}Z · ${st.first.band} ${st.first.mode}`, 90, 490, 38, accent, 700);
      }
      const day = (title: string, d: { count: number; countries: number }, y: number) => {
        text(title, 80, y, 44, "#c9d1da", 500);
        text(d.count ? fmt(d.count * k) : "–", 80, y + 130, 120, "#ffffff", 900);
        text(d.count ? `contacts, ${d.countries} ${d.countries === 1 ? "country" : "countries"}` : "off the air", 330, y + 110, 40, accent, 700);
      };
      day("🎄 Christmas Day", st.christmas, 620);
      day("🎆 New Year's Day", st.newYearsDay, 830);
    } else {
      label(`${year} in numbers`);
      const tiles: [string, string][] = [
        [fmt(st.total), "contacts"],
        [fmt(st.countries), "countries"],
        [fmt(st.fresh.length), "new countries"],
        [st.far ? `${fmt(st.far.km)} km` : "–", "furthest"],
        [st.bestDay ? fmt(st.bestDay[1]) : "–", "best day"],
        [st.bandList[0]?.[0] ?? "–", "top band"],
      ];
      tiles.forEach(([v, l], i) => {
        const tx = 80 + (i % 2) * 470;
        const ty = 270 + Math.floor(i / 2) * 230;
        g.fillStyle = "rgba(255,255,255,0.06)";
        g.fillRect(tx, ty, 440, 200);
        // Big, but shrunk to fit the tile (a long distance is wider than a count).
        let size = 84;
        g.font = `900 ${size}px "Segoe UI", system-ui, sans-serif`;
        while (size > 40 && g.measureText(v).width > 380) g.font = `900 ${(size -= 4)}px "Segoe UI", system-ui, sans-serif`;
        text(v, tx + 30, ty + 110, size, "#ffffff", 900);
        text(l, tx + 30, ty + 165, 34, accent, 700);
      });
    }
    g.restore();
    text(`${call || ""} · QSOXchange`, SIZE - 50, SIZE - 40, 28, "rgba(255,255,255,0.45)", 600, "right");
  }

  async function saveCard() {
    if (!canvas) return;
    paused = true;
    cardAt = performance.now() - 5000;
    draw(performance.now());
    try {
      const blob = await new Promise<Blob | null>((r) => canvas!.toBlob(r, "image/png"));
      if (!blob) throw new Error("the picture couldn't be made");
      const path = await save({ title: "Save this card", defaultPath: `${call || "log"}-${year}-${card + 1}.png`, filters: [{ name: "PNG picture", extensions: ["png"] }] });
      if (!path) return;
      await api.savePng(path, Array.from(new Uint8Array(await blob.arrayBuffer())));
      note = `Saved: ${path}`;
    } catch (e) {
      note = `Couldn't save it: ${errorText(e)}`;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowRight") next();
    else if (e.key === "ArrowLeft") go(card - 1);
    else if (e.key === " ") paused = !paused;
    else return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<Modal title="Your year in review" {onclose} wide>
  <div class="top">
    <select bind:value={year} aria-label="Year">
      {#each years as y (y)}<option value={y}>{y}</option>{/each}
    </select>
    <span class="muted small">Click the right or left of the card (or the arrow keys) to move on or back; space pauses.</span>
  </div>
  <div class="stage">
    <canvas bind:this={canvas} width={SIZE} height={SIZE} aria-label="Your year in review, card {card + 1} of {CARDS}"></canvas>
    <button class="half left" onclick={() => go(card - 1)} aria-label="Back"></button>
    <button class="half right" onclick={next} aria-label="On"></button>
  </div>
  <div class="actions">
    <button onclick={() => (paused = !paused)}>{paused ? "▶ Play" : "❚❚ Pause"}</button>
    <button onclick={saveCard} title="Save this card as a square picture to share">Save this card</button>
    {#if note}<span class="note" class:bad={note.startsWith("Couldn't")}>{note}</span>{/if}
  </div>
</Modal>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 10px;
  }
  .small {
    font-size: 0.8rem;
  }
  .stage {
    position: relative;
    /* Square, and never taller than the window leaves room for (the header and buttons). */
    width: min(540px, 100%, calc(100vh - 220px));
    margin: 0 auto;
  }
  canvas {
    display: block;
    width: 100%;
    height: auto;
    border-radius: 12px;
  }
  .half {
    all: unset;
    position: absolute;
    top: 0;
    bottom: 0;
    width: 50%;
    cursor: pointer;
  }
  /* Invisible, whatever the app's buttons do on hover or focus: the card shows through. */
  .stage .half,
  .stage .half:hover,
  .stage .half:active,
  .stage .half:focus-visible {
    background: transparent;
    border: none;
    box-shadow: none;
  }
  .half.left {
    left: 0;
  }
  .half.right {
    right: 0;
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: center;
    margin-top: 10px;
  }
  .note {
    font-size: 0.8rem;
    color: var(--ok);
    word-break: break-all;
  }
  .note.bad {
    color: var(--bad);
  }
</style>
