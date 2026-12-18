<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { logIndex } from "$lib/logindex";
  import { save } from "@tauri-apps/plugin-dialog";
  import PopOutButton from "./PopOutButton.svelte";
  import HeardDialog from "./HeardDialog.svelte";
  import { api, type HeardReport, type HeardStatus, type Place, type QsoRow, type Spot } from "$lib/api";
  import { locatorToLatLon } from "$lib/contestinfo";
  import { LAND_BOTTOM, LAND_TOP } from "$lib/landdata";
  import { dxccAt, isLand, landed } from "$lib/geogrid";
  import { gridStatus, squareAt, squareCorner, squareOf } from "$lib/grids";
  import { rotator, turnTo } from "$lib/rotator.svelte";
  import { subsolarPoint } from "$lib/sun";
  import { santaAt } from "$lib/festive";

  let {
    spots,
    qsos,
    general = false,
    burst = null,
    locator = "",
    fill = false,
    call = "",
    ownSpots = [],
    heard = [],
    heardStatus = null,
    place = null,
    onspot,
    onpopout,
  }: {
    /** The cluster spots, oldest first: each new one is drawn as an arc. */
    spots: Spot[];
    /** The log: a new contact is drawn as an arc from your station to theirs. */
    qsos: QsoRow[];
    /** In a general log a spot of a country not yet worked is marked as needed. */
    general?: boolean;
    /** A country to celebrate: rings and sparks burst from it (a new one just logged). */
    burst?: { dxcc: number; big: boolean } | null;
    /** The station's grid square: where your station is on the map. */
    locator?: string;
    /** Fill the window it is in (a popped-out map), instead of keeping a 2:1 shape. */
    fill?: boolean;
    /** The station's callsign, for the saved picture's title. */
    call?: string;
    /** Spots of your own call, oldest first: where you're heard. */
    ownSpots?: Spot[];
    /** Stations that heard you, from the Reverse Beacon Network and PSK Reporter. */
    heard?: HeardReport[];
    heardStatus?: HeardStatus | null;
    /** Where the call being typed is: a path to it is drawn from your station. */
    place?: Place | null;
    /** A spot clicked: tune to it and fill its call. */
    onspot?: (spot: Spot) => void;
    /** Pop this panel out into its own window; none when it already is. */
    onpopout?: () => void;
  } = $props();

  // ── Settings ──────────────────────────────────────────────────────────────

  /** A colour for each band, so the map shows which are open. */
  const BAND_ORDER = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];
  const BAND_COLORS: Record<string, string> = {
    "160m": "#ff6b6b",
    "80m": "#ff9f5a",
    "60m": "#ffc65a",
    "40m": "#ffe14a",
    "30m": "#b6e35a",
    "20m": "#4be0a0",
    "17m": "#3fd0e8",
    "15m": "#5aa0ff",
    "12m": "#8e7dff",
    "10m": "#d77dff",
    "6m": "#ff7dc8",
  };
  const bandIndex = (b: string) => (BAND_ORDER.includes(b) ? BAND_ORDER.indexOf(b) : 99);

  type Proj = "flat" | "azimuth" | "globe";
  const PROJS: { id: Proj; name: string; title: string }[] = [
    { id: "flat", name: "World", title: "The whole world, flat" },
    { id: "azimuth", name: "Beam", title: "Centred on you: straight lines are the beam heading, and rings show distance" },
    { id: "globe", name: "Globe", title: "A globe you can turn by dragging" },
  ];

  const KEY = "qsoxchange.map";
  type Layers = { spots: boolean; qsos: boolean; heard: boolean; log: boolean; night: boolean; ambient: boolean; toMe: boolean; dxcc: boolean; grid: boolean; aurora: boolean };
  const DEFAULT_LAYERS: Layers = { spots: true, qsos: true, heard: true, log: false, night: true, ambient: true, toMe: true, dxcc: false, grid: false, aurora: false };
  /** What the land and sea look like: dots, NASA's Blue Marble (with the Black Marble's city lights by night), the
   * lights alone, or Esri's imagery or street map (fetched from Esri, so they need the internet). */
  type Look = "dots" | "satellite" | "lights" | "esri" | "esristreet";
  const LOOKS: { id: Look; name: string; title: string }[] = [
    { id: "dots", name: "Dots", title: "The land as dots: the clearest under spots and arcs" },
    { id: "satellite", name: "Satellite", title: "NASA's Blue Marble: the Earth from space. With Greyline on, the night side shows the city lights" },
    { id: "lights", name: "City lights", title: "NASA's Black Marble: the Earth at night, its city lights" },
    { id: "esri", name: "Esri imagery", title: "Esri's World Imagery: satellite and aerial photos of the world (needs the internet)" },
    { id: "esristreet", name: "Esri streets", title: "Esri's World Street Map: countries, roads and places (needs the internet)" },
  ];
  function loadSaved(): { layers: Layers; proj: Proj; look: Look } {
    try {
      const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
      const { proj, look, ...rest } = v ?? {};
      return {
        layers: { ...DEFAULT_LAYERS, ...rest },
        proj: PROJS.some((p) => p.id === proj) ? proj : "flat",
        look: LOOKS.some((l) => l.id === look) ? look : "dots",
      };
    } catch {
      return { layers: { ...DEFAULT_LAYERS }, proj: "flat", look: "dots" };
    }
  }
  const saved = loadSaved();
  let layers = $state<Layers>(saved.layers);
  let proj = $state<Proj>(saved.proj);
  let look = $state<Look>(saved.look);
  function cycleLook() {
    look = LOOKS[(LOOKS.findIndex((l) => l.id === look) + 1) % LOOKS.length].id;
    remember();
  }
  function remember() {
    try {
      localStorage.setItem(KEY, JSON.stringify({ ...layers, proj, look }));
    } catch {
      // Not remembered: lasts until the app closes.
    }
  }
  function toggle(k: keyof Layers) {
    layers[k] = !layers[k];
    remember();
  }

  // ── The view: which map, how far in, and where it is centred ─────────────

  const D2R = Math.PI / 180;
  const FLAT_LAT = (LAND_TOP + LAND_BOTTOM) / 2;
  let zoom = $state(1);
  let cLon = $state(0);
  let cLat = $state(FLAT_LAT);
  let W = 0;
  let H = 0;
  let dpr = 1;
  /** Where the station is. */
  let home = $derived(locatorToLatLon(locator));

  const zoomMax = () => (proj === "flat" ? 16 : 10);
  /** Pixels per degree (flat) or per radian (the round maps) at this zoom. */
  function scale() {
    if (proj === "flat") return Math.min(W / 360, H / (LAND_TOP - LAND_BOTTOM)) * zoom;
    if (proj === "azimuth") return (Math.min(W, H) / 2 / Math.PI) * 0.97 * zoom;
    return (Math.min(W, H) / 2) * 0.94 * zoom;
  }
  const wrap180 = (d: number) => ((((d + 180) % 360) + 360) % 360) - 180;

  /** The beam heading (short path) and distance from your station to a place. */
  function fromMe(lat: number, lon: number): { deg: number; km: number } | null {
    if (!home) return null;
    const p1 = home.lat * D2R;
    const p2 = lat * D2R;
    const dl = (lon - home.lon) * D2R;
    const a = Math.sin((p2 - p1) / 2) ** 2 + Math.cos(p1) * Math.cos(p2) * Math.sin(dl / 2) ** 2;
    const km = 2 * 6371 * Math.asin(Math.min(1, Math.sqrt(a)));
    const deg = ((Math.atan2(Math.sin(dl) * Math.cos(p2), Math.cos(p1) * Math.sin(p2) - Math.sin(p1) * Math.cos(p2) * Math.cos(dl)) / D2R) + 360) % 360;
    return { deg: Math.round(deg), km: Math.round(km) };
  }

  /** Back to the default view for the map being shown: all of the world, or centred on you. */
  function resetView() {
    zoom = 1;
    if (proj === "flat") {
      cLon = 0;
      cLat = FLAT_LAT;
    } else {
      cLon = home?.lon ?? 0;
      cLat = home?.lat ?? 20;
    }
  }
  function centreOnMe() {
    if (!home) return;
    cLon = home.lon;
    cLat = proj === "flat" ? Math.max(-60, Math.min(75, home.lat)) : home.lat;
  }
  function cycleMap() {
    proj = PROJS[(PROJS.findIndex((p) => p.id === proj) + 1) % PROJS.length].id;
    resetView();
    remember();
  }
  function zoomBy(f: number, at?: { x: number; y: number }) {
    const before = at && proj === "flat" ? unproject(at.x, at.y) : null;
    zoom = Math.min(zoomMax(), Math.max(1, zoom * f));
    if (before && at) {
      // Keep what's under the pointer where it is.
      const s = scale();
      cLon = before[0] - (at.x - W / 2) / s;
      cLat = Math.max(-60, Math.min(75, before[1] + (at.y - H / 2) / s));
    }
  }

  /** Where a place is on the canvas, and which copy of the world it is in (flat map), or null if it's out of sight. */
  function project(lon: number, lat: number): [number, number, number] | null {
    const s = scale();
    if (proj === "flat") {
      const d = lon - cLon;
      const k = Math.round(d / 360);
      return [W / 2 + (d - k * 360) * s, H / 2 - (lat - cLat) * s, k];
    }
    const la = lat * D2R;
    const dl = (lon - cLon) * D2R;
    const la0 = cLat * D2R;
    const cosc = Math.sin(la0) * Math.sin(la) + Math.cos(la0) * Math.cos(la) * Math.cos(dl);
    const x = Math.cos(la) * Math.sin(dl);
    const y = Math.cos(la0) * Math.sin(la) - Math.sin(la0) * Math.cos(la) * Math.cos(dl);
    if (proj === "globe") return cosc < 0 ? null : [W / 2 + s * x, H / 2 - s * y, 0];
    const c = Math.acos(Math.min(1, Math.max(-1, cosc)));
    const k = c < 1e-9 ? 1 : c / Math.sin(c);
    return [W / 2 + s * k * x, H / 2 - s * k * y, 0];
  }

  /** The place under a point of the canvas, or null if it isn't on the map. */
  function unproject(px: number, py: number): [number, number] | null {
    const s = scale();
    const dx = (px - W / 2) / s;
    const dy = -(py - H / 2) / s;
    if (proj === "flat") {
      const lat = cLat + dy;
      return lat > 90 || lat < -90 ? null : [wrap180(cLon + dx), lat];
    }
    const rho = Math.hypot(dx, dy);
    if (rho < 1e-9) return [cLon, cLat];
    let c = rho;
    if (proj === "globe") {
      if (rho > 1) return null;
      c = Math.asin(rho);
    } else if (c > Math.PI) return null;
    const la0 = cLat * D2R;
    const sinc = Math.sin(c);
    const cosc = Math.cos(c);
    const lat = Math.asin(Math.max(-1, Math.min(1, cosc * Math.sin(la0) + (dy * sinc * Math.cos(la0)) / rho)));
    const lon = cLon + Math.atan2(dx * sinc, rho * Math.cos(la0) * cosc - dy * Math.sin(la0) * sinc) / D2R;
    return [wrap180(lon), lat / D2R];
  }

  // ── The land, and the sun ─────────────────────────────────────────────────

  /** Where the sun is overhead now: its declination (radians) and longitude (degrees). */
  function sun(now: Date) {
    const p = subsolarPoint(now);
    return { dec: p.lat * D2R, lon: p.lon };
  }
  const elevation = (lat: number, lon: number, s: { dec: number; lon: number }) => {
    const la = lat * D2R;
    const h = (lon - s.lon) * D2R;
    return Math.sin(la) * Math.sin(s.dec) + Math.cos(la) * Math.cos(s.dec) * Math.cos(h);
  };
  /** The gray line: for each longitude, the latitude where the sun is on the horizon. */
  let terminator: [number, number][] = [];
  let terminatorKey = -1;
  function computeTerminator(s: { dec: number; lon: number }, ref: number) {
    terminator = [];
    for (let lo = -180; lo <= 180; lo += 2) {
      let best: [number, number] | null = null;
      for (let la = 85; la >= -85; la -= 1) {
        const e = elevation(la, lo, s);
        if (!best || Math.abs(e) < Math.abs(best[0])) best = [e, la];
      }
      terminator.push([lo, best![1]]);
    }
    terminatorKey = Math.floor(ref / 60_000);
  }

  // ── NASA's pictures of the Earth: flat maps of the world, -180° to 180°, 90°N at the top ──────────

  type Picture = { w: number; h: number; px: Uint8ClampedArray };
  const PICTURES = { day: "maps/blue-marble.jpg", night: "maps/black-marble.jpg" } as const;
  /** Esri's maps, as Web Mercator tiles, made into a flat world like NASA's. */
  const ESRI = {
    esri: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile",
    esristreet: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Street_Map/MapServer/tile",
  } as const;
  type PictureId = keyof typeof PICTURES | keyof typeof ESRI;
  const pictures: Partial<Record<PictureId, Picture>> = {};
  const loading = new Set<PictureId>();

  /** Esri's world at zoom 3 (8 × 8 tiles, 2048 pixels across), turned from Web Mercator into a flat map of the world
   * (latitude straight down the picture), as `paintPicture` samples. Beyond 85° (where Mercator stops) the edge
   * row is repeated.
   *
   * Kept out of the way of everything else, which shares this thread (the band spectrum's animation especially):
   * it waits until start-up has settled, then turns the picture a strip of rows at a time, letting the rest draw
   * between strips, on canvases kept in memory rather than on the graphics card, so reading them back doesn't stall. */
  async function loadEsri(which: keyof typeof ESRI) {
    if (pictures[which] || loading.has(which)) return;
    loading.add(which);
    try {
      await afterStartup();
      const Z = 3;
      const N = 1 << Z;
      const S = 256 * N;
      const merc = document.createElement("canvas");
      merc.width = merc.height = S;
      const mg = merc.getContext("2d", { willReadFrequently: true })!;
      const tiles: Promise<void>[] = [];
      for (let x = 0; x < N; x++)
        for (let y = 0; y < N; y++) {
          const img = new Image();
          img.crossOrigin = "anonymous";
          img.src = `${ESRI[which]}/${Z}/${y}/${x}`;
          tiles.push(img.decode().then(() => mg.drawImage(img, x * 256, y * 256)));
        }
      await Promise.all(tiles);
      const w = S;
      const h = S / 2;
      const px = new Uint8ClampedArray(w * h * 4);
      const ROWS = 32;
      const strip = document.createElement("canvas");
      strip.width = w;
      strip.height = ROWS;
      const sg = strip.getContext("2d", { willReadFrequently: true })!;
      for (let v0 = 0; v0 < h; v0 += ROWS) {
        const n = Math.min(ROWS, h - v0);
        for (let r = 0; r < n; r++) {
          const v = v0 + r;
          const lat = Math.min(85.05, Math.max(-85.05, 90 - ((v + 0.5) / h) * 180)) * D2R;
          const y = ((1 - Math.log(Math.tan(lat) + 1 / Math.cos(lat)) / Math.PI) / 2) * S;
          sg.drawImage(merc, 0, Math.min(S - 1, Math.max(0, Math.floor(y))), S, 1, 0, r, S, 1);
        }
        px.set(sg.getImageData(0, 0, w, n).data, v0 * w * 4);
        // The spectrum and the rest draw between strips.
        await new Promise((r) => setTimeout(r, 0));
      }
      pictures[which] = { w, h, px };
      picturesVersion++;
    } catch {
      lookProblem = "Couldn't fetch Esri's map: is there an internet connection?";
    } finally {
      loading.delete(which);
    }
  }

  /** A moment after the window has opened: what's needed at start-up goes first. */
  function afterStartup(): Promise<void> {
    const since = performance.now();
    const wait = Math.max(0, 2500 - since);
    return new Promise((r) => setTimeout(r, wait));
  }
  /** Bumped as each picture arrives, so the map is drawn again with it. */
  let picturesVersion = $state(0);
  let lookProblem = $state("");
  function loadPicture(which: keyof typeof PICTURES) {
    if (pictures[which] || loading.has(which)) return;
    loading.add(which);
    const img = new Image();
    img.src = PICTURES[which];
    img
      .decode()
      .then(() => {
        const c = document.createElement("canvas");
        c.width = img.naturalWidth;
        c.height = img.naturalHeight;
        const g = c.getContext("2d", { willReadFrequently: true })!;
        g.drawImage(img, 0, 0);
        pictures[which] = { w: c.width, h: c.height, px: g.getImageData(0, 0, c.width, c.height).data };
        picturesVersion++;
      })
      .catch(() => (lookProblem = "Couldn't load the map picture"))
      .finally(() => loading.delete(which));
  }
  // Each picture is read only when it's wanted: some 30 MB each once unpacked.
  $effect(() => {
    if (look === "satellite") loadPicture("day");
    if (look === "lights" || (look === "satellite" && layers.night)) loadPicture("night");
    if (look === "esri" || look === "esristreet") loadEsri(look);
  });

  /** The picture under every few pixels of the map, whatever its projection, for `paintBase`. By day the Blue
   * Marble (or Esri's map); with Greyline on, the Black Marble's lights on the night side (or Esri's darkened), the two
   * blended across the gray line. */
  let pictureCanvas: HTMLCanvasElement | null = null;
  function paintPicture(g: CanvasRenderingContext2D, sn: { dec: number; lon: number }) {
    const day = look === "satellite" ? pictures.day : look === "esri" || look === "esristreet" ? pictures[look] : undefined;
    // City lights on the night side with NASA's picture; Esri's maps are shaded instead.
    const night = look === "lights" || (layers.night && look === "satellite") ? pictures.night : undefined;
    if (!day && !night) return;
    // Every other pixel: the pictures are no sharper than that until the map is well zoomed in, and it keeps dragging smooth.
    const step = W * H > 200_000 ? 2 : 1;
    const cw = Math.ceil(W / step);
    const ch = Math.ceil(H / step);
    const out = new ImageData(cw, ch);
    const o = out.data;
    const sd = Math.sin(sn.dec);
    const cd = Math.cos(sn.dec);
    const sample = (p: Picture, lon: number, lat: number) => {
      const u = Math.min(p.w - 1, Math.max(0, Math.floor(((lon + 180) / 360) * p.w)));
      const v = Math.min(p.h - 1, Math.max(0, Math.floor(((90 - lat) / 180) * p.h)));
      return (v * p.w + u) * 4;
    };
    for (let j = 0; j < ch; j++) {
      for (let i = 0; i < cw; i++) {
        const p = unproject((i + 0.5) * step, (j + 0.5) * step);
        if (!p) continue;
        const k = (j * cw + i) * 4;
        let r: number, gr: number, b: number;
        if (day) {
          const a = sample(day, p[0], p[1]);
          [r, gr, b] = [day.px[a], day.px[a + 1], day.px[a + 2]];
          if (layers.night) {
            // How far into day: 0 below 6° under the horizon, 1 from 3° above it.
            const la = p[1] * D2R;
            const e = Math.sin(la) * sd + Math.cos(la) * cd * Math.cos((p[0] - sn.lon) * D2R);
            const t = Math.min(1, Math.max(0, (e + 0.105) / 0.157));
            if (night) {
              const n = sample(night, p[0], p[1]);
              r = r * t + night.px[n] * (1 - t);
              gr = gr * t + night.px[n + 1] * (1 - t);
              b = b * t + night.px[n + 2] * (1 - t);
            } else {
              const f = 0.25 + 0.75 * t;
              r *= f;
              gr *= f;
              b *= f;
            }
          }
        } else {
          const n = sample(night!, p[0], p[1]);
          [r, gr, b] = [night!.px[n], night!.px[n + 1], night!.px[n + 2]];
        }
        o[k] = r;
        o[k + 1] = gr;
        o[k + 2] = b;
        o[k + 3] = 255;
      }
    }
    pictureCanvas ??= document.createElement("canvas");
    pictureCanvas.width = cw;
    pictureCanvas.height = ch;
    pictureCanvas.getContext("2d")!.putImageData(out, 0, 0);
    g.imageSmoothingEnabled = true;
    g.drawImage(pictureCanvas, 0, 0, cw * step, ch * step);
  }

  // ── Drawing ───────────────────────────────────────────────────────────────

  let canvas: HTMLCanvasElement | undefined = $state();
  let colors = { line: "#ffa630", need: "#f0d85a", fg: "#ece6dc", worked: "#2a78d6", confirmed: "#9ec5f4" };
  let colorsAt = 0;
  function readColors() {
    if (!canvas) return;
    const cs = getComputedStyle(canvas);
    colors = {
      line: cs.getPropertyValue("--accent").trim() || colors.line,
      need: cs.getPropertyValue("--warn").trim() || colors.need,
      fg: cs.getPropertyValue("--fg").trim() || colors.fg,
      worked: cs.getPropertyValue("--dxcc-worked").trim() || colors.worked,
      confirmed: cs.getPropertyValue("--dxcc-confirmed").trim() || colors.confirmed,
    };
    colorsAt = performance.now();
  }

  const base = typeof document === "undefined" ? null : document.createElement("canvas");
  let baseSig = "";
  let baseAt = 0;

  /** A line through places, lifting the pen where it goes out of sight or round the back of the world. */
  /** The great circle from your station on heading `az`, as [lon, lat] points, `km` long. */
  function beam(az: number, km = 20000): [number, number][] {
    if (!home) return [];
    const [p1, l1, b] = [home.lat * D2R, home.lon * D2R, az * D2R];
    const pts: [number, number][] = [];
    for (let d = 0; d <= km; d += 250) {
      const a = d / 6371;
      const p2 = Math.asin(Math.sin(p1) * Math.cos(a) + Math.cos(p1) * Math.sin(a) * Math.cos(b));
      const l2 = l1 + Math.atan2(Math.sin(b) * Math.sin(a) * Math.cos(p1), Math.cos(a) - Math.sin(p1) * Math.sin(p2));
      pts.push([wrap180(l2 / D2R), p2 / D2R]);
    }
    return pts;
  }

  /** Where the antenna points (and where it's turning to), from your station. */
  function drawBeam(g: CanvasRenderingContext2D) {
    const st = rotator.status;
    if (!home || !st.set_up) return;
    g.save();
    g.lineCap = "round";
    if (st.target != null) {
      g.strokeStyle = colors.fg;
      g.globalAlpha = 0.5;
      g.lineWidth = 1.2;
      g.setLineDash([4, 4]);
      g.beginPath();
      polyline(g, beam(st.target));
      g.stroke();
      g.setLineDash([]);
    }
    if (st.azimuth != null) {
      g.strokeStyle = colors.line;
      g.globalAlpha = 0.85;
      g.lineWidth = 2.2;
      g.shadowColor = colors.line;
      g.shadowBlur = 6;
      g.beginPath();
      polyline(g, beam(st.azimuth));
      g.stroke();
    }
    g.restore();
  }

  function polyline(g: CanvasRenderingContext2D, pts: [number, number][]) {
    let prev: [number, number, number] | null = null;
    for (const [lo, la] of pts) {
      const p = project(lo, la);
      if (p && prev && p[2] === prev[2] && Math.hypot(p[0] - prev[0], p[1] - prev[1]) < Math.max(W, H) * 0.5) g.lineTo(p[0], p[1]);
      else if (p) g.moveTo(p[0], p[1]);
      prev = p;
    }
  }

  /** The land as dots, shaded darker where it's night, with the graticule and the gray line. Redrawn when the view changes. */
  function paintBase() {
    if (!canvas || !base || !W) return;
    readColors();
    if (base.width !== canvas.width || base.height !== canvas.height) {
      base.width = canvas.width;
      base.height = canvas.height;
    }
    const g = base.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    const ref = scrubAt ?? Date.now();
    const sn = sun(new Date(ref));
    const s = scale();
    const pictured = look !== "dots";
    if (pictured) paintPicture(g, sn);

    // The edge of a round map.
    if (proj !== "flat") {
      const R = proj === "globe" ? s : s * Math.PI;
      g.beginPath();
      g.arc(W / 2, H / 2, R, 0, 6.2832);
      if (proj === "globe" && !pictured) {
        g.fillStyle = colors.line;
        g.globalAlpha = 0.05;
        g.fill();
      }
      g.strokeStyle = colors.line;
      g.globalAlpha = 0.35;
      g.lineWidth = 1;
      g.stroke();
    }

    // Graticule.
    g.strokeStyle = colors.fg;
    g.globalAlpha = 0.07;
    g.lineWidth = 1;
    g.beginPath();
    for (let lo = -180; lo < 180; lo += 30) {
      const line: [number, number][] = [];
      for (let la = -80; la <= 80; la += 4) line.push([lo, la]);
      polyline(g, line);
    }
    for (let la = -60; la <= 60; la += 30) {
      const line: [number, number][] = [];
      for (let lo = -180; lo <= 180; lo += 4) line.push([lo, la]);
      polyline(g, line);
    }
    g.stroke();

    // Distance rings round the centre of the beam map.
    if (proj === "azimuth") {
      g.strokeStyle = colors.line;
      g.fillStyle = colors.fg;
      g.font = "10px ui-monospace, Menlo, monospace";
      for (const km of [5000, 10000, 15000]) {
        const r = (km / 6371) * s;
        g.globalAlpha = 0.18;
        g.setLineDash([2, 4]);
        g.beginPath();
        g.arc(W / 2, H / 2, r, 0, 6.2832);
        g.stroke();
        g.setLineDash([]);
        g.globalAlpha = 0.45;
        g.fillText(`${km / 1000}k km`, W / 2 + 4, H / 2 - r - 3);
      }
    }

    // Day and night over the whole map, the sea too, with the gray line (from 6° below the horizon
    // to 3° above, when the sun rises or sets) as a band of its own.
    if (layers.night && !pictured) {
      const cell = Math.max(3, Math.round(W / 240));
      const day = new Path2D();
      const night = new Path2D();
      const grey = new Path2D();
      for (let y = 0; y < H; y += cell) {
        for (let x = 0; x < W; x += cell) {
          const p = unproject(x + cell / 2, y + cell / 2);
          if (!p) continue;
          const e = elevation(p[1], p[0], sn);
          (e < -0.105 ? night : e < 0.052 ? grey : day).rect(x, y, cell, cell);
        }
      }
      g.fillStyle = colors.fg;
      g.globalAlpha = 0.045;
      g.fill(day);
      g.fillStyle = "#000";
      g.globalAlpha = 0.3;
      g.fill(night);
      g.fillStyle = colors.line;
      g.globalAlpha = 0.13;
      g.fill(grey);
      g.globalAlpha = 1;
    }

    // The land, as a regular grid of dots on the screen.
    const pitch = Math.max(4, W / 190);
    const r = pitch * 0.3;
    const ox = proj === "flat" ? pitch / 2 + ((((-cLon * s) % pitch) + pitch) % pitch) : pitch / 2;
    const oy = proj === "flat" ? pitch / 2 + ((((cLat * s) % pitch) + pitch) % pitch) : pitch / 2;
    const LEVELS = 5;
    const paths = Array.from({ length: LEVELS }, () => new Path2D());
    // With the DXCC layer, the land is coloured by its entity: not worked, worked, confirmed.
    const byStatus = layers.dxcc && general ? [new Path2D(), new Path2D(), new Path2D()] : null;
    // On a picture the land is already there: dots only for the DXCC layer.
    for (let y = oy; y < H && (!pictured || byStatus); y += pitch) {
      for (let x = ox; x < W; x += pitch) {
        const p = unproject(x, y);
        if (!p || !isLand(p[0], p[1])) continue;
        if (byStatus) {
          const d = dxccAt(p[0], p[1]);
          const path = byStatus[d ? (dxccStatus.get(d) ?? 0) : 0];
          path.moveTo(x + r, y);
          path.arc(x, y, r, 0, 6.2832);
          continue;
        }
        // Day is full strength, night fades, with a soft band at the terminator.
        const k = layers.night ? Math.min(1, Math.max(0, (elevation(p[1], p[0], sn) + 0.12) / 0.24)) : 1;
        const path = paths[Math.min(LEVELS - 1, Math.floor(k * LEVELS))];
        path.moveTo(x + r, y);
        path.arc(x, y, r, 0, 6.2832);
      }
    }
    g.fillStyle = colors.line;
    paths.forEach((path, i) => {
      g.globalAlpha = 0.16 + (0.44 * (i + 0.5)) / LEVELS;
      g.fill(path);
    });
    if (byStatus) {
      g.globalAlpha = 0.22;
      g.fillStyle = colors.line;
      g.fill(byStatus[0]);
      g.globalAlpha = 1;
      g.fillStyle = colors.worked;
      g.fill(byStatus[1]);
      g.fillStyle = colors.confirmed;
      g.fill(byStatus[2]);
      // Entities too small for the land table: a dot at their middle, a ring if not worked.
      const dot = Math.max(2.5, r * 1.5);
      for (const [d, [la, lo]] of coords) {
        if (landed.has(d)) continue;
        const p = project(lo, la);
        if (!p) continue;
        const st = dxccStatus.get(d) ?? 0;
        g.beginPath();
        g.arc(p[0], p[1], dot, 0, 6.2832);
        if (st) {
          g.fillStyle = st === 2 ? colors.confirmed : colors.worked;
          g.fill();
        } else {
          g.globalAlpha = 0.5;
          g.strokeStyle = colors.line;
          g.lineWidth = 1;
          g.stroke();
          g.globalAlpha = 1;
        }
      }
    }

    if (layers.grid) paintGrids(g, s);

    // The aurora: NOAA's forecast chance, a soft green glow over the poles.
    if (layers.aurora && auroraPts.length) {
      const deg = proj === "flat" ? s : s * D2R;
      const rad = Math.max(2, deg * 0.8);
      g.globalCompositeOperation = "lighter";
      g.fillStyle = "#3dff8f";
      for (let i = 0; i + 2 < auroraPts.length; i += 3) {
        const p = project(auroraPts[i], auroraPts[i + 1]);
        if (!p) continue;
        // Faint at a few per cent, full at about 40: the ovals glow rather than paint the map.
        g.globalAlpha = Math.min(0.5, Math.max(0.03, (auroraPts[i + 2] - 2) / 70));
        g.beginPath();
        g.arc(p[0], p[1], rad, 0, 6.2832);
        g.fill();
      }
      g.globalCompositeOperation = "source-over";
      g.globalAlpha = 1;
    }

    // Every contact in the log, a dot in its band's colour.
    if (layers.log && logPts.length) {
      const byBand = new Map<string, Path2D>();
      for (const q of logPts) {
        if ((bandOnly && q.band !== bandOnly) || q.t > ref) continue;
        const p = project(q.lon, q.lat);
        if (!p) continue;
        let path = byBand.get(q.band);
        if (!path) byBand.set(q.band, (path = new Path2D()));
        path.moveTo(p[0] + 2, p[1]);
        path.arc(p[0], p[1], 2, 0, 6.2832);
      }
      g.globalAlpha = 0.85;
      for (const [band, path] of byBand) {
        g.fillStyle = BAND_COLORS[band] ?? colors.fg;
        g.fill(path);
      }
    }

    if (layers.night) {
      if (terminatorKey !== Math.floor(ref / 60_000) || !terminator.length) computeTerminator(sn, ref);
      g.strokeStyle = colors.line;
      g.globalAlpha = 0.55;
      g.setLineDash([3, 4]);
      g.beginPath();
      polyline(g, terminator);
      g.stroke();
      g.setLineDash([]);
      // Where the sun is overhead.
      const at = project(sn.lon, sn.dec / D2R);
      if (at) {
        g.globalAlpha = 0.9;
        g.strokeStyle = colors.need;
        g.fillStyle = colors.need;
        g.lineWidth = 1.5;
        g.beginPath();
        g.arc(at[0], at[1], 4, 0, 6.2832);
        g.fill();
        g.beginPath();
        for (let i = 0; i < 8; i++) {
          const a = (i * Math.PI) / 4;
          g.moveTo(at[0] + Math.cos(a) * 6.5, at[1] + Math.sin(a) * 6.5);
          g.lineTo(at[0] + Math.cos(a) * 9.5, at[1] + Math.sin(a) * 9.5);
        }
        g.stroke();
        g.lineWidth = 1;
      }
    }
    g.globalAlpha = 1;
    baseAt = Date.now();
  }

  function resize() {
    if (!canvas) return;
    const r = canvas.getBoundingClientRect();
    if (r.width < 50 || r.height < 30) return;
    dpr = Math.min(2, window.devicePixelRatio || 1);
    W = Math.round(r.width);
    H = Math.round(r.height);
    canvas.width = W * dpr;
    canvas.height = H * dpr;
    baseSig = "";
  }

  // ── Arcs ──────────────────────────────────────────────────────────────────

  const TRAVEL = 1300;
  const LIFE = 9000;
  const MAX_ARCS = 80;
  const STEPS = 40;
  const reduced = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  type LL = [number, number]; // [lat, lon]
  /** One station that heard you. */
  interface HeardPt {
    call: string;
    lat: number;
    lon: number;
    freq_khz: number;
    band: string;
    mode: string;
    snr: number | null;
    t: number;
    source: "rbn" | "psk" | "cluster";
  }
  const SOURCE_NAME = { rbn: "Reverse Beacon Network", psk: "PSK Reporter", cluster: "DX cluster" };
  interface Arc {
    /** A spot, a contact of yours, or a station that spotted you. */
    kind: "spot" | "qso" | "heard";
    /** Where it starts and ends; none for a spot with no known start (then just the landing is drawn). */
    from: LL | null;
    to: LL;
    v0: [number, number, number];
    v1: [number, number, number];
    omega: number;
    call: string;
    spot?: Spot;
    /** For a station that heard you: what it heard. */
    hp?: HeardPt;
    needed: boolean;
    /** The spot's band, for its colour. */
    band: string;
    /** The station is at the start of the arc (spots drawn towards you), not the end. */
    flip: boolean;
    t0: number;
  }
  let arcs: Arc[] = [];
  let lastSpotArc = 0;
  /** Where each station was drawn on the last frame, for hover and click. */
  let hits: { x: number; y: number; arc: Arc }[] = [];

  const vec = ([lat, lon]: LL): [number, number, number] => {
    const la = lat * D2R;
    const lo = lon * D2R;
    return [Math.cos(la) * Math.cos(lo), Math.cos(la) * Math.sin(lo), Math.sin(la)];
  };
  const dot3 = (a: number[], b: number[]) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

  function makeArc(kind: Arc["kind"], from: LL | null, to: LL, call: string, extra: Partial<Arc>, at: number): Arc {
    const v0 = vec(from ?? to);
    const v1 = vec(to);
    return {
      kind,
      from,
      to,
      v0,
      v1,
      omega: Math.acos(Math.min(1, Math.max(-1, dot3(v0, v1)))),
      call,
      needed: false,
      band: "",
      flip: false,
      t0: reduced ? at - TRAVEL - 2000 : at,
      ...extra,
    };
  }

  function addArc(kind: Arc["kind"], from: LL | null, to: LL, call: string, extra: Partial<Arc> = {}, at = performance.now()) {
    if (kind === "spot") lastSpotArc = performance.now();
    arcs.push(makeArc(kind, from, to, call, extra, at));
    if (arcs.length > MAX_ARCS) arcs.splice(0, arcs.length - MAX_ARCS);
  }

  /** Points along the great circle of an arc, on the canvas, with the arc lifted off the map in the middle. */
  function trace(a: Arc): ([number, number, number] | null)[] {
    const out: ([number, number, number] | null)[] = [];
    if (!a.from || a.omega < 1e-4) return out;
    const s = scale();
    const dist = a.omega * (proj === "flat" ? s / D2R : s);
    const lift = Math.min(0.26 * dist, H * 0.4);
    const sinO = Math.sin(a.omega);
    for (let i = 0; i <= STEPS; i++) {
      const t = i / STEPS;
      const w0 = Math.sin((1 - t) * a.omega) / sinO;
      const w1 = Math.sin(t * a.omega) / sinO;
      const x = w0 * a.v0[0] + w1 * a.v1[0];
      const y = w0 * a.v0[1] + w1 * a.v1[1];
      const z = w0 * a.v0[2] + w1 * a.v1[2];
      const p = project(Math.atan2(y, x) / D2R, Math.asin(Math.max(-1, Math.min(1, z))) / D2R);
      out.push(p ? [p[0], p[1] - lift * Math.sin(Math.PI * t), p[2]] : null);
    }
    return out;
  }

  /** The part of a trace from `t0` to `t1` (0 to 1), brighter towards its head. */
  function drawTrail(g: CanvasRenderingContext2D, pts: ([number, number, number] | null)[], t0: number, t1: number, alpha: number, width: number) {
    const i0 = Math.floor(t0 * STEPS);
    const i1 = Math.min(STEPS, Math.ceil(t1 * STEPS));
    g.lineWidth = width;
    for (let i = i0; i < i1; i++) {
      const p = pts[i];
      const q = pts[i + 1];
      if (!p || !q || p[2] !== q[2] || Math.hypot(p[0] - q[0], p[1] - q[1]) > Math.max(W, H) * 0.5) continue;
      g.globalAlpha = alpha * (0.25 + (0.75 * (i - i0 + 1)) / (i1 - i0));
      g.beginPath();
      g.moveTo(p[0], p[1]);
      g.lineTo(q[0], q[1]);
      g.stroke();
    }
    g.globalAlpha = 1;
  }
  const headAt = (pts: ([number, number, number] | null)[], t: number): [number, number] | null => {
    const f = t * STEPS;
    const i = Math.min(STEPS - 1, Math.floor(f));
    const p = pts[i];
    const q = pts[i + 1];
    if (!p || !q || p[2] !== q[2]) return null;
    const u = f - i;
    return [p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u];
  };

  function dot(g: CanvasRenderingContext2D, x: number, y: number, color: string, r: number, glow: number) {
    g.fillStyle = color;
    g.shadowColor = color;
    g.shadowBlur = glow;
    g.beginPath();
    g.arc(x, y, r, 0, 6.2832);
    g.fill();
    g.shadowBlur = 0;
  }

  // ── Where the spots and contacts come from ────────────────────────────────

  let coords = new Map<number, LL>();
  let coordsReady = $state(false);
  /** Why nothing can be placed, when that's so. */
  let problem = $state("");
  let worked = $derived(general ? logIndex(qsos).dxcc : new Set<number>());

  /** For the DXCC layer: each entity's best, 1 worked or 2 confirmed (by LoTW or card, as DXCC counts), on the band chosen. */
  let dxccStatus = $derived.by(() => {
    const m = new Map<number, 1 | 2>();
    if (!general) return m;
    for (const q of qsos) {
      if (q.dxcc == null || q.qtc || (bandOnly && q.band !== bandOnly)) continue;
      const st = q.lotw_rcvd.toUpperCase() === "Y" || q.qsl_rcvd.toUpperCase() === "Y" ? 2 : 1;
      if ((m.get(q.dxcc) ?? 0) < st) m.set(q.dxcc, st);
    }
    return m;
  });
  /** For the grid layer, in a general log: the squares worked in the database's other logs too. */
  let otherGrids = $state.raw<[string, string, boolean][]>([]);
  let gridsTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    // Read again a moment after the log changes, and when the layer is turned on.
    void qsos;
    if (!general || !layers.grid) return;
    clearTimeout(gridsTimer);
    gridsTimer = setTimeout(() => api.gridsWorked().then((g) => (otherGrids = g)).catch(() => {}), 1500);
    return () => clearTimeout(gridsTimer);
  });
  /** Each square's best, 1 worked or 2 confirmed (LoTW or card), on the band chosen: this log's and, in a general log, every log's. */
  let squares = $derived.by(() => {
    const rows: [string, string, boolean][] = general ? [...otherGrids] : [];
    for (const q of qsos) {
      const g = q.qtc ? "" : squareOf(q.rcvd_locator);
      if (g) rows.push([g, q.band, q.lotw_rcvd.toUpperCase() === "Y" || q.qsl_rcvd.toUpperCase() === "Y"]);
    }
    return gridStatus(rows, bandOnly);
  });
  let gridCounts = $derived.by(() => {
    let w = 0;
    let cf = 0;
    for (const v of squares.values()) v === 2 ? cf++ : w++;
    return { worked: w, confirmed: cf };
  });
  /** Changes with the squares, so the map is painted again. */
  let gridVersion = 0;
  $effect(() => {
    void squares;
    gridVersion++;
  });

  /** The grid layer: the fields' lines, the squares' when zoomed in, and each square worked or confirmed filled in. */
  function paintGrids(g: CanvasRenderingContext2D, s: number) {
    const deg = proj === "flat" ? s : s * D2R;
    g.strokeStyle = colors.line;
    g.lineWidth = 1;
    // The fields (20° by 10°), and when a square is big enough to see, the squares.
    const steps: [number, number, number][] = [[20, 10, 0.35]];
    if (deg * 2 >= 12) steps.push([2, 1, 0.14]);
    for (const [dx, dy, alpha] of steps) {
      g.globalAlpha = alpha;
      g.beginPath();
      for (let lon = -180; lon <= 180; lon += dx) {
        const pts: [number, number][] = [];
        for (let lat = -90; lat <= 90; lat += Math.min(dy, 5)) pts.push([lon, lat]);
        polyline(g, pts);
      }
      for (let lat = -90; lat <= 90; lat += dy) {
        const pts: [number, number][] = [];
        for (let lon = -180; lon <= 180; lon += Math.min(dx, 5)) pts.push([lon, lat]);
        polyline(g, pts);
      }
      g.stroke();
    }
    // The squares worked: each as its four corners, so it follows any projection.
    const fills = [new Path2D(), new Path2D()];
    for (const [sq, st] of squares) {
      const [lo, la] = squareCorner(sq);
      const corners = [project(lo, la), project(lo + 2, la), project(lo + 2, la + 1), project(lo, la + 1)];
      if (corners.some((c) => !c) || corners.some((c) => c![2] !== corners[0]![2])) continue;
      const path = fills[st - 1];
      path.moveTo(corners[0]![0], corners[0]![1]);
      for (const c of corners.slice(1)) path.lineTo(c![0], c![1]);
      path.closePath();
    }
    g.globalAlpha = 0.55;
    g.fillStyle = colors.worked;
    g.fill(fills[0]);
    g.globalAlpha = 0.75;
    g.fillStyle = colors.confirmed;
    g.fill(fills[1]);
    // Their names, when there's room.
    if (deg * 2 >= 34) {
      g.globalAlpha = 0.7;
      g.fillStyle = colors.fg;
      g.font = `${Math.min(12, Math.max(8, deg * 0.5))}px system-ui, sans-serif`;
      g.textAlign = "center";
      g.textBaseline = "middle";
      for (let lon = -180; lon < 180; lon += 2) {
        for (let lat = -90; lat < 90; lat += 1) {
          const p = project(lon + 1, lat + 0.5);
          if (!p || p[0] < 0 || p[0] > W || p[1] < 0 || p[1] > H) continue;
          g.fillText(squareAt(lon + 1, lat + 0.5), p[0], p[1]);
        }
      }
    }
    g.globalAlpha = 1;
  }

  let dxccCounts = $derived.by(() => {
    let w = 0;
    let cf = 0;
    for (const v of dxccStatus.values()) v === 2 ? cf++ : w++;
    return { worked: w, confirmed: cf };
  });
  /** Celebrations under way: where, when they started, and how big. */
  let bursts: { at: LL; t0: number; big: boolean; sparks: { a: number; v: number }[] }[] = [];
  $effect(() => {
    const b = burst;
    if (!b) return;
    const at = untrack(() => coords.get(b.dxcc));
    if (!at) return;
    const n = b.big ? 28 : 14;
    bursts.push({
      at,
      t0: performance.now(),
      big: b.big,
      sparks: Array.from({ length: n }, (_, i) => ({ a: (i / n) * Math.PI * 2 + Math.random() * 0.3, v: 0.6 + Math.random() * 0.6 })),
    });
  });

  /** NOAA's aurora forecast, while the Aurora layer is on: [lon, lat, chance %] flat. */
  let auroraPts: number[] = [];
  let auroraFor = $state("");
  let auroraNote = $state("");
  let auroraVersion = 0;
  $effect(() => {
    if (!layers.aurora) return;
    let stop = false;
    const fetchIt = () =>
      api
        .aurora()
        .then((a) => {
          if (stop) return;
          auroraPts = a.points;
          auroraFor = a.forecast;
          auroraNote = "";
          auroraVersion++;
        })
        .catch((e) => (auroraNote = String(e)));
    fetchIt();
    const t = setInterval(fetchIt, 10 * 60_000);
    return () => {
      stop = true;
      clearInterval(t);
    };
  });

  /** Where you're heard, as a chart of its own. */
  let heardOpen = $state(false);
  /** Entity names, for the tooltip over the DXCC layer. */
  let entityNames = new Map<number, string>();

  function spotArc(s: Spot, at: number) {
    if (s.dxcc == null) return;
    const to = coords.get(s.dxcc);
    if (!to) return;
    const needed = general && !untrack(() => worked).has(s.dxcc);
    const band = s.band ?? "";
    if (layers.toMe && home) {
      // Towards you: the DX is where it starts.
      addArc("spot", to, [home.lat, home.lon], s.call, { spot: s, needed, band, flip: true }, at);
      return;
    }
    const from = s.spotter_dxcc != null ? (coords.get(s.spotter_dxcc) ?? null) : null;
    addArc("spot", from, to, s.call, { spot: s, needed, band }, at);
  }

  // ── Looking back in time ──────────────────────────────────────────────────

  /** The moment being looked at, or null for now. */
  let scrubAt = $state<number | null>(null);
  /** Minutes before now (0 or less), for the slider. */
  let scrubBack = $state(0);
  let maxBack = $state(60);
  let playing = $state(false);
  let speed = $state(120);
  const SPEEDS = [30, 120, 600];

  function goLive() {
    scrubAt = null;
    scrubBack = 0;
    playing = false;
    arcs = [];
    standingAt = 0;
  }
  /** Look at `back` minutes ago (negative). */
  function scrubTo(back: number) {
    if (back > -0.5) return goLive();
    scrubAt = Date.now() + back * 60_000;
    scrubBack = back;
    arcs = [];
    standingAt = 0;
  }
  function togglePlay() {
    if (playing) {
      playing = false;
      return;
    }
    // From live, start an hour back (or as far as the history goes).
    if (scrubAt === null) scrubTo(-Math.min(maxBack, 60));
    playing = true;
  }
  /** Fly the spots and reports between two moments, as playback passes them. */
  function flyBetween(from: number, to: number) {
    const now = performance.now();
    let i = 0;
    for (const s of latest) {
      const t = spotMs(s);
      if (t > from && t <= to && i < 14) spotArc(s, now + i++ * 120);
    }
    for (const h of heardPoints()) if (h.t > from && h.t <= to && i < 24) heardArc(h, now + i++ * 120);
  }
  /** What the Heard button says: what it shows, and how each source is getting on. */
  let heardTitle = $derived.by(() => {
    const src = (name: string, x?: { on: boolean; ok: boolean; detail: string }) => (x?.on ? `${name}: ${x.ok ? "listening" : x.detail || "connecting"}` : `${name}: off (Settings, DX cluster)`);
    return `Where you are heard: a ring for each station that heard your call in the last half hour, and an arc from you when a new one arrives. ${src("Reverse Beacon Network", heardStatus?.rbn)}. ${src("PSK Reporter", heardStatus?.psk)}. The DX cluster's spots of your call are always included.`;
  });
  const clock = (t: number) => new Date(t).toISOString().slice(11, 16) + "Z";
  const backText = (m: number) => {
    const a = Math.round(-m);
    return a >= 60 ? `${Math.floor(a / 60)} h ${String(a % 60).padStart(2, "0")} min ago` : `${a} min ago`;
  };

  /** Stations spotted in the last half hour, kept on the map as dots after their arcs have faded. */
  let latest: Spot[] = [];
  let standing: Arc[] = [];
  let standingAt = 0;
  /** The moment the standing dots were worked out for. */
  let standingRef = 0;
  let bandsPresent = $state<[string, number][]>([]);
  /** Show only this band's spots. */
  let bandOnly = $state<string | null>(null);
  const STAND_MS = 30 * 60_000;
  function refreshStanding() {
    standingAt = performance.now();
    const ref = scrubAt ?? Date.now();
    standingRef = ref;
    const cut = ref - STAND_MS;
    const seen = new Map<string, Spot>();
    let oldest = Date.now();
    for (const s of latest) {
      const t = spotMs(s);
      if (t < oldest) oldest = t;
      if (s.dxcc != null && t >= cut && t <= ref) seen.set(s.call, s);
    }
    for (const h of heardList) oldest = Math.min(oldest, ms(h.time));
    // How far back the slider goes: as far as there are spots, up to six hours.
    maxBack = Math.max(30, Math.min(360, Math.ceil((Date.now() - oldest) / 60_000)));
    standing = [];
    const counts = new Map<string, number>();
    for (const s of [...seen.values()].slice(-200)) {
      const to = coords.get(s.dxcc!);
      if (!to) continue;
      standing.push(makeArc("spot", null, to, s.call, { spot: s, needed: general && !worked.has(s.dxcc!), band: s.band ?? "" }, 0));
      counts.set(s.band ?? "?", (counts.get(s.band ?? "?") ?? 0) + 1);
    }
    bandsPresent = [...counts].sort(([a], [b]) => bandIndex(a) - bandIndex(b));
    refreshHeard(ref);
  }

  // New spots arrive at the end of the list; draw each as it comes. The first look, or a changed filter, only sets the starting point.
  let lastSpot: Spot | undefined;
  $effect(() => {
    const list = spots;
    const ready = coordsReady;
    untrack(() => {
      if (!ready) return;
      const idx = lastSpot ? list.lastIndexOf(lastSpot) : -1;
      if (scrubAt !== null) {
        // Looking back in time: new spots just join the history.
      } else if (!lastSpot || idx < 0) {
        // Fly the latest few in, so the map isn't still at the start.
        list.slice(-8).forEach((s, i) => spotArc(s, performance.now() + i * 450));
      } else {
        list.slice(idx + 1, idx + 13).forEach((s, i) => spotArc(s, performance.now() + i * 180));
      }
      lastSpot = list[list.length - 1];
      latest = list;
      standingAt = 0;
    });
  });

  // A new contact is an arc from the station to theirs.
  let lastCount = -1;
  $effect(() => {
    const n = qsos.length;
    untrack(() => {
      const added = lastCount >= 0 ? n - lastCount : 0;
      lastCount = n;
      if (added < 1 || added > 3 || !home) return;
      for (const q of qsos.slice(-added)) {
        if (q.qtc) continue;
        api
          .callPlace(q.call)
          .then((p) => {
            if (p && home) addArc("qso", [home.lat, home.lon], [p.lat, p.lon], q.call);
          })
          .catch(() => {});
      }
    });
  });

  // Your log on the map: a place for each contact, from its grid square if it has one, else its country.
  let logPts: { lat: number; lon: number; band: string; t: number }[] = [];
  let logVersion = 0;
  const callCache = new Map<string, LL | null>();
  const usable = (loc: string) => loc.trim().length >= 4 && !!locatorToLatLon(loc);
  function qsoPlace(q: QsoRow): LL | null {
    if (usable(q.rcvd_locator)) {
      const p = locatorToLatLon(q.rcvd_locator)!;
      return [p.lat, p.lon];
    }
    if (q.dxcc != null && coords.has(q.dxcc)) return coords.get(q.dxcc)!;
    return callCache.get(q.call) ?? null;
  }
  let syncing = false;
  async function syncLog(list: QsoRow[]) {
    if (syncing) return;
    syncing = true;
    try {
      const need = [...new Set(list.filter((q) => !q.qtc && !usable(q.rcvd_locator) && !(q.dxcc != null && coords.has(q.dxcc)) && !callCache.has(q.call)).map((q) => q.call))];
      for (let i = 0; i < need.length; i += 400) {
        const chunk = need.slice(i, i + 400);
        const res = await api.callPlaces(chunk);
        chunk.forEach((c, j) => callCache.set(c, res[j] ? [res[j]![0], res[j]![1]] : null));
      }
      const seen = new Map<string, (typeof logPts)[number]>();
      const pts: typeof logPts = [];
      for (const q of list) {
        if (q.qtc) continue;
        const p = qsoPlace(q);
        if (!p) continue;
        const key = `${p[0].toFixed(1)}|${p[1].toFixed(1)}|${q.band}`;
        const t = ms(q.time);
        const was = seen.get(key);
        if (was) {
          was.t = Math.min(was.t, t);
          continue;
        }
        const pt = { lat: p[0], lon: p[1], band: q.band, t };
        seen.set(key, pt);
        pts.push(pt);
      }
      logPts = pts;
      logVersion++;
    } catch {
      // The log just isn't drawn.
    } finally {
      syncing = false;
    }
  }
  $effect(() => {
    const list = qsos;
    const on = layers.log;
    const ready = coordsReady;
    untrack(() => {
      if (on && ready) void syncLog(list);
    });
  });

  // Stations that heard you: the Reverse Beacon Network, PSK Reporter, and cluster spots of your call.
  let heardList: HeardReport[] = [];
  let ownList: Spot[] = [];
  let heardStanding: Arc[] = [];
  const ms = (iso: string) => new Date(iso).getTime();
  /** A spot's time in milliseconds, worked out once. */
  const spotTimes = new WeakMap<Spot, number>();
  const spotMs = (s: Spot) => {
    let t = spotTimes.get(s);
    if (t === undefined) spotTimes.set(s, (t = ms(s.time)));
    return t;
  };
  /** Everything that heard you, worked out again only when the lists change. */
  let heardAll: HeardPt[] = [];
  function heardPoints(): HeardPt[] {
    return heardAll;
  }
  function buildHeardPoints(): HeardPt[] {
    const out: HeardPt[] = heardList.map((h) => ({ call: h.call, lat: h.lat, lon: h.lon, freq_khz: h.freq_khz, band: h.band ?? "", mode: h.mode, snr: h.snr, t: ms(h.time), source: h.source }));
    for (const s of ownList) {
      const c = s.spotter_dxcc != null ? coords.get(s.spotter_dxcc) : undefined;
      if (c) out.push({ call: s.spotter, lat: c[0], lon: c[1], freq_khz: s.freq_khz, band: s.band ?? "", mode: "", snr: null, t: ms(s.time), source: "cluster" });
    }
    return out;
  }
  function heardArc(h: HeardPt, at: number) {
    if (!home) return;
    addArc("heard", [home.lat, home.lon], [h.lat, h.lon], h.call, { hp: h, band: h.band }, at);
  }
  function refreshHeard(ref: number) {
    const seen = new Map<string, HeardPt>();
    for (const h of heardPoints()) if (h.t <= ref && h.t >= ref - STAND_MS) {
      const key = `${h.call}|${h.band}`;
      if (!seen.has(key) || seen.get(key)!.t < h.t) seen.set(key, h);
    }
    heardStanding = [...seen.values()].slice(-300).map((h) => makeArc("heard", null, [h.lat, h.lon], h.call, { hp: h, band: h.band }, 0));
  }
  let heardPrimed = false;
  let lastHeard: HeardReport | undefined;
  $effect(() => {
    const list = heard;
    untrack(() => {
      const idx = lastHeard ? list.lastIndexOf(lastHeard) : -1;
      // The reports already there at the start only mark the map; each that arrives after it flies.
      if (heardPrimed && scrubAt === null && (lastHeard ? idx >= 0 : true)) {
        list
          .slice(idx + 1)
          .slice(-12)
          .forEach((h, i) => heardArc({ call: h.call, lat: h.lat, lon: h.lon, freq_khz: h.freq_khz, band: h.band ?? "", mode: h.mode, snr: h.snr, t: ms(h.time), source: h.source }, performance.now() + i * 250));
      }
      heardPrimed = true;
      lastHeard = list[list.length - 1];
      heardList = list;
      heardAll = buildHeardPoints();
      standingAt = 0;
    });
  });
  let ownPrimed = false;
  let lastOwn: Spot | undefined;
  $effect(() => {
    const list = ownSpots;
    const ready = coordsReady;
    untrack(() => {
      if (!ready) return;
      const idx = lastOwn ? list.lastIndexOf(lastOwn) : -1;
      if (ownPrimed && scrubAt === null && (lastOwn ? idx >= 0 : true)) {
        list.slice(idx + 1).slice(-8).forEach((s, i) => {
          const c = s.spotter_dxcc != null ? coords.get(s.spotter_dxcc) : undefined;
          if (c) heardArc({ call: s.spotter, lat: c[0], lon: c[1], freq_khz: s.freq_khz, band: s.band ?? "", mode: "", snr: null, t: ms(s.time), source: "cluster" }, performance.now() + i * 250);
        });
      }
      ownPrimed = true;
      lastOwn = list[list.length - 1];
      ownList = list;
      heardAll = buildHeardPoints();
      standingAt = 0;
    });
  });

  /** Fly the last half hour of spots again, one after the other. */
  function replay() {
    const cut = Date.now() - STAND_MS;
    const seen = new Map<string, Spot>();
    for (const s of latest) if (new Date(s.time).getTime() >= cut && (!bandOnly || s.band === bandOnly)) seen.set(`${s.call}|${s.freq_khz}`, s);
    const now = performance.now();
    [...seen.values()].slice(-60).forEach((s, i) => spotArc(s, now + i * 300));
  }

  /** A dashed line from your station to the place of the call being typed, with beam heading and distance. */
  function previewPath(g: CanvasRenderingContext2D, font: string) {
    if (!place || !home) return;
    const a = makeArc("qso", [home.lat, home.lon], [place.lat, place.lon], "", {}, 0);
    const pts = trace(a);
    g.save();
    g.strokeStyle = colors.fg;
    g.lineWidth = 1.2;
    g.setLineDash([5, 4]);
    g.shadowColor = colors.fg;
    g.shadowBlur = 4;
    drawTrail(g, pts, 0, 1, 0.75, 1.2);
    g.restore();
    const m = project(place.lon, place.lat);
    const r = fromMe(place.lat, place.lon);
    if (!m || !r) return;
    g.strokeStyle = colors.fg;
    g.lineWidth = 1.3;
    g.beginPath();
    g.arc(m[0], m[1], 5, 0, 6.2832);
    g.stroke();
    const long = (r.deg + 180) % 360;
    const text = `${place.country}  ${r.deg}°  ${r.km.toLocaleString()} km  ·  long path ${long}°  ${(40030 - r.km).toLocaleString()} km`;
    g.font = font;
    const w = g.measureText(text).width + 12;
    const x = Math.max(4, Math.min(m[0] + 10, W - w - 4));
    const y = Math.max(16, Math.min(m[1] - 6, H - 8));
    g.fillStyle = "rgb(0 0 0 / 0.72)";
    g.fillRect(x, y - 12, w, 16);
    g.fillStyle = colors.fg;
    g.fillText(text, x + 6, y);
  }

  // ── Each frame ────────────────────────────────────────────────────────────

  let needed = $state(0);
  let live = $state(0);
  let last = 0;
  let raf = 0;

  function frame(now: number) {
    raf = requestAnimationFrame(frame);
    // About 30 frames a second is plenty, and kinder to the laptop.
    if (now - last < 33 || !canvas || !base || !W) return;
    const last0 = last;
    last = now;
    if (now - colorsAt > 2000) {
      const was = colors.line;
      readColors();
      if (colors.line !== was) baseSig = "";
    }
    // A replay redraws the background as its clock moves: each minute, or with a picture (whose every pixel is
    // sampled again) each ten, in which the gray line moves 2.5°.
    const sig = `${proj}|${look}:${picturesVersion}|${zoom.toFixed(3)}|${cLon.toFixed(2)}|${cLat.toFixed(2)}|${W}x${H}|${layers.night}|${layers.log}|${layers.dxcc}|${layers.grid}:${gridVersion}|${layers.aurora}:${auroraVersion}|${logVersion}|${bandOnly}|${Math.floor((scrubAt ?? 0) / (look === "dots" ? 60_000 : 600_000))}`;
    if (scrubAt !== null && playing) {
      const prev = scrubAt;
      scrubAt = prev + (now - last0) * speed;
      flyBetween(prev, scrubAt);
      if (scrubAt >= Date.now()) goLive();
    }
    if (scrubAt !== null) scrubBack = (scrubAt - Date.now()) / 60_000;
    if (sig !== baseSig || Date.now() - baseAt > 60_000) {
      paintBase();
      baseSig = sig;
    }
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    g.drawImage(base, 0, 0, W, H);
    hits = [];
    const tone = (band: string) => BAND_COLORS[band] ?? colors.line;
    const shown = (band: string) => !bandOnly || band === bandOnly;
    const mono = "500 10px ui-monospace, Menlo, monospace";

    if (layers.spots) {
      if (now - standingAt > 30_000 || !standingAt || (scrubAt !== null && Math.abs(scrubAt - standingRef) > 20_000)) refreshStanding();
      for (const d of standing) {
        if (!shown(d.band)) continue;
        const p = project(d.to[1], d.to[0]);
        if (!p) continue;
        g.globalAlpha = d.needed ? 0.95 : 0.55;
        dot(g, p[0], p[1], tone(d.band), d.needed ? 2.6 : 1.9, d.needed ? 6 : 0);
        if (d.needed) {
          g.strokeStyle = colors.need;
          g.lineWidth = 1;
          g.beginPath();
          g.arc(p[0], p[1], 4.5, 0, 6.2832);
          g.stroke();
        }
        hits.push({ x: p[0], y: p[1], arc: d });
      }
      g.globalAlpha = 1;
      // Between new spots, fly recent ones again so the map keeps moving.
      if (layers.ambient && !reduced && scrubAt === null && standing.length && now - lastSpotArc > 1600) {
        const pool = standing.filter((d) => shown(d.band));
        const needy = pool.filter((d) => d.needed);
        const from = needy.length && Math.random() < 0.4 ? needy : pool;
        const pick = from[Math.floor(Math.random() * from.length)];
        if (pick?.spot) spotArc(pick.spot, now);
        lastSpotArc = now;
      }
    }

    if (layers.heard) {
      if (now - standingAt > 30_000 || !standingAt || (scrubAt !== null && Math.abs(scrubAt - standingRef) > 20_000)) refreshStanding();
      for (const d of heardStanding) {
        if (!shown(d.band)) continue;
        const p = project(d.to[1], d.to[0]);
        if (!p) continue;
        g.strokeStyle = tone(d.band);
        g.globalAlpha = 0.8;
        g.lineWidth = 1.3;
        g.beginPath();
        g.arc(p[0], p[1], 3.2, 0, 6.2832);
        g.stroke();
        g.globalAlpha = 1;
        hits.push({ x: p[0], y: p[1], arc: d });
      }
    }

    // The path to the call being typed, with its beam heading and distance.
    if (place && home) previewPath(g, mono);

    let n = 0;
    let nd = 0;
    for (let i = arcs.length - 1; i >= 0; i--) {
      const a = arcs[i];
      const age = now - a.t0;
      if (age > TRAVEL + LIFE) {
        arcs.splice(i, 1);
        continue;
      }
      if (age < 0) continue;
      if ((a.kind === "spot" && (!layers.spots || !shown(a.band))) || (a.kind === "qso" && !layers.qsos) || (a.kind === "heard" && (!layers.heard || !shown(a.band)))) continue;
      const col = a.kind === "qso" ? colors.fg : tone(a.band);
      const trav = Math.min(1, age / TRAVEL);
      const after = Math.max(0, age - TRAVEL);
      const fade = Math.max(0, 1 - after / LIFE);
      n++;
      if (a.needed && a.kind === "spot") nd++;
      const pts = trace(a);
      const line = pts.length > 0;
      g.strokeStyle = col;
      g.shadowColor = col;
      g.shadowBlur = 7;
      if (line && trav < 1) {
        drawTrail(g, pts, Math.max(0, trav - 0.45), trav, 1, a.kind === "qso" ? 2 : 1.6);
        const h = headAt(pts, trav);
        if (h) dot(g, h[0], h[1], col, 2.2, 10);
      } else if (line) {
        drawTrail(g, pts, 0, 1, 0.55 * fade ** 1.3, a.kind === "qso" ? 1.5 : 1.1);
      }
      g.shadowBlur = 0;

      const strong = a.needed || a.kind === "qso" || a.kind === "heard";
      // The station is where the arc starts (spots towards you) or where it ends.
      const at = a.flip ? a.from! : a.to;
      const far = a.flip ? a.to : a.from;
      const m = project(at[1], at[0]);
      const markAge = a.flip ? age : after;
      const marked = a.flip ? trav > 0 : trav >= 1 || !line;
      // The other end gets a small ring when the arc reaches it.
      if (far && (a.flip ? trav >= 1 && after < 900 : trav > 0)) {
        const f = project(far[1], far[0]);
        if (f) {
          g.strokeStyle = col;
          if (a.flip) {
            g.globalAlpha = 1 - after / 900;
            g.lineWidth = 1.2;
            g.beginPath();
            g.arc(f[0], f[1], 3 + (after / 900) * 9, 0, 6.2832);
            g.stroke();
          } else {
            g.globalAlpha = 0.7;
            dot(g, f[0], f[1], col, 1.5, 0);
          }
          g.globalAlpha = 1;
        }
      }
      if (marked && m) {
        const ripple = markAge < 1600 ? markAge / 1600 : 1;
        g.globalAlpha = Math.max(0.4, fade);
        dot(g, m[0], m[1], col, strong ? 3.4 : 2.6, strong ? 12 : 6);
        g.globalAlpha = 1;
        if (ripple < 1) {
          g.strokeStyle = a.needed ? colors.need : col;
          g.globalAlpha = (1 - ripple) * (strong ? 0.85 : 0.5);
          g.lineWidth = 1.3;
          g.beginPath();
          g.arc(m[0], m[1], 4 + ripple * (strong ? 18 : 11), 0, 6.2832);
          g.stroke();
          g.globalAlpha = 1;
        }
        // Name the station for a few seconds.
        if (markAge < 3800 && (a.kind !== "spot" || a.flip || a.needed)) {
          g.globalAlpha = Math.min(1, (3800 - markAge) / 1200) * 0.9;
          g.fillStyle = a.needed ? colors.need : colors.fg;
          g.font = mono;
          g.fillText(a.call, m[0] + 7, m[1] - 6);
          g.globalAlpha = 1;
        }
        hits.push({ x: m[0], y: m[1], arc: a });
      }
    }
    live = n;
    needed = nd;

    // A new one: rings spread from the country and sparks fly out, for about four seconds.
    for (let i = bursts.length - 1; i >= 0; i--) {
      const b = bursts[i];
      const age = (now - b.t0) / (b.big ? 4200 : 3000);
      if (age >= 1) {
        bursts.splice(i, 1);
        continue;
      }
      const p = project(b.at[1], b.at[0]);
      if (!p) continue;
      const reach = b.big ? 70 : 40;
      const col = b.big ? colors.need : colors.line;
      g.strokeStyle = col;
      g.shadowColor = col;
      g.shadowBlur = 10;
      for (const k of reduced ? [0.5] : [0, 0.18, 0.36]) {
        const r = Math.max(0, age - k) / (1 - k);
        if (age < k || r >= 1) continue;
        g.globalAlpha = (1 - r) * 0.9;
        g.lineWidth = 2;
        g.beginPath();
        g.arc(p[0], p[1], 4 + r * reach, 0, 6.2832);
        g.stroke();
      }
      if (!reduced) {
        g.fillStyle = col;
        for (const sp of b.sparks) {
          const d = (1 - (1 - age) ** 2) * reach * 1.2 * sp.v;
          g.globalAlpha = (1 - age) * 0.95;
          g.beginPath();
          g.arc(p[0] + Math.cos(sp.a) * d, p[1] + Math.sin(sp.a) * d, b.big ? 2.2 : 1.6, 0, 6.2832);
          g.fill();
        }
      }
      // The country's own dot, glowing at the middle.
      g.globalAlpha = 1 - age * 0.6;
      dot(g, p[0], p[1], col, b.big ? 5 : 3.5, 18);
      g.shadowBlur = 0;
      g.globalAlpha = 1;
    }

    drawBeam(g);
    if (home) {
      const p = project(home.lon, home.lat);
      if (p) {
        const pulse = reduced ? 0.5 : (now % 2400) / 2400;
        g.strokeStyle = colors.line;
        g.globalAlpha = 1 - pulse;
        g.lineWidth = 1.2;
        g.beginPath();
        g.arc(p[0], p[1], 3 + pulse * 12, 0, 6.2832);
        g.stroke();
        g.globalAlpha = 1;
        dot(g, p[0], p[1], colors.fg, 3, 12);
      }
    }

    // Christmas Eve: Santa's sleigh, following midnight westward round the world.
    const santa = santaAt(scrubAt !== null ? new Date(scrubAt) : new Date());
    if (santa) {
      const p = project(santa.lon, santa.lat);
      if (p) {
        const bob = reduced ? 0 : Math.sin(now / 400) * 3;
        g.font = "18px system-ui, sans-serif";
        g.textAlign = "center";
        g.shadowColor = "rgb(255 220 120 / 0.9)";
        g.shadowBlur = 10;
        g.fillText("🦌🦌🛷", p[0], p[1] + bob);
        g.shadowBlur = 0;
        g.font = "600 10px system-ui, sans-serif";
        g.fillStyle = colors.fg;
        const h = Math.floor(santa.left);
        g.fillText(`Santa · ${h ? `${h} h ` : ""}${Math.round((santa.left - h) * 60)} min to go`, p[0], p[1] + bob + 14);
        g.textAlign = "left";
      }
    }
  }

  // ── Saving a picture ──────────────────────────────────────────────────────

  let pictureNote = $state("");
  /** The map as a PNG with a title and the key to the colours, pictureNote where the user chooses. */
  async function savePicture() {
    if (!canvas || !W) return;
    pictureNote = "";
    try {
      const k = dpr;
      const head = Math.round(34 * k);
      const foot = Math.round(26 * k);
      const out = document.createElement("canvas");
      out.width = canvas.width;
      out.height = canvas.height + head + foot;
      const g = out.getContext("2d")!;
      const cs = getComputedStyle(canvas);
      g.fillStyle = cs.getPropertyValue("--readout-bg").trim() || "#0a0a08";
      g.fillRect(0, 0, out.width, out.height);
      g.drawImage(canvas, 0, head);
      const when = new Date(scrubAt ?? Date.now());
      const title = `${call || "QSOXchange"} · ${PROJS.find((p) => p.id === proj)?.name} map`;
      g.fillStyle = colors.line;
      g.font = `600 ${15 * k}px ui-sans-serif, system-ui, sans-serif`;
      g.textBaseline = "middle";
      g.fillText(title, 12 * k, head / 2);
      g.fillStyle = colors.fg;
      g.font = `${12 * k}px ui-monospace, Menlo, monospace`;
      g.textAlign = "right";
      g.fillText(`${when.toISOString().slice(0, 16).replace("T", " ")}Z`, out.width - 12 * k, head / 2);
      // The key to the band colours, and where it came from.
      g.textAlign = "left";
      let x = 12 * k;
      const y = head + canvas.height + foot / 2;
      for (const [b] of bandsPresent) {
        g.fillStyle = BAND_COLORS[b] ?? colors.line;
        g.beginPath();
        g.arc(x + 4 * k, y, 4 * k, 0, 6.2832);
        g.fill();
        g.fillStyle = colors.fg;
        g.font = `${11 * k}px ui-monospace, Menlo, monospace`;
        g.fillText(b, x + 12 * k, y);
        x += (g.measureText(b).width + 26 * k);
      }
      g.textAlign = "right";
      g.fillStyle = colors.fg;
      g.globalAlpha = 0.6;
      g.fillText("QSOXchange", out.width - 12 * k, y);
      g.globalAlpha = 1;
      const blob = await new Promise<Blob | null>((done) => out.toBlob(done, "image/png"));
      if (!blob) throw new Error("The picture couldn't be made");
      const stamp = when.toISOString().slice(0, 16).replace(/[-:]/g, "").replace("T", "-");
      const path = await save({ title: "Save the map as a picture", defaultPath: `QSOXchange-map-${stamp}Z.png`, filters: [{ name: "PNG picture", extensions: ["png"] }] });
      if (!path) return;
      await api.savePng(path, Array.from(new Uint8Array(await blob.arrayBuffer())));
      pictureNote = "Saved";
    } catch (e) {
      pictureNote = `Not pictureNote: ${e}`;
    }
    setTimeout(() => (pictureNote = ""), 4000);
  }

  // ── Pointer: hover, click, drag and zoom ──────────────────────────────────

  let tip = $state<{ x: number; y: number; call: string; text: string } | null>(null);
  let drag: { x: number; y: number; lon: number; lat: number; moved: boolean } | null = null;
  let dragging = $state(false);

  function near(e: PointerEvent | MouseEvent) {
    if (!canvas) return null;
    const r = canvas.getBoundingClientRect();
    const x = e.clientX - r.left;
    const y = e.clientY - r.top;
    let best: (typeof hits)[number] | null = null;
    let bd = 12;
    for (const h of hits) {
      const d = Math.hypot(h.x - x, h.y - y);
      if (d < bd) {
        bd = d;
        best = h;
      }
    }
    return { hit: best, x, y };
  }

  function down(e: PointerEvent) {
    if (e.button !== 0 || !canvas) return;
    canvas.setPointerCapture(e.pointerId);
    drag = { x: e.clientX, y: e.clientY, lon: cLon, lat: cLat, moved: false };
  }

  /** Over the grid layer: the square under the pointer, and how it stands. */
  function gridTip(e: PointerEvent): typeof tip {
    const box = canvas!.getBoundingClientRect();
    const x = e.clientX - box.left;
    const y = e.clientY - box.top;
    const p = unproject(x, y);
    if (!p) return null;
    const sq = squareAt(p[0], p[1]);
    const st = squares.get(sq) ?? 0;
    const on = bandOnly ? ` on ${bandOnly}` : "";
    return {
      x: Math.max(2, Math.min(x + 12, canvas!.clientWidth - 150)),
      y: Math.max(2, y - 50),
      call: sq,
      text: st === 2 ? `Confirmed${on}` : st === 1 ? `Worked${on}, not confirmed` : `Not worked${on}`,
    };
  }

  /** Over the DXCC layer: the entity under the pointer, and how it stands. */
  function countryTip(e: PointerEvent): typeof tip {
    const box = canvas!.getBoundingClientRect();
    const x = e.clientX - box.left;
    const y = e.clientY - box.top;
    const p = unproject(x, y);
    if (!p || !isLand(p[0], p[1])) return null;
    const d = dxccAt(p[0], p[1]);
    if (!d) return null;
    const st = dxccStatus.get(d) ?? 0;
    const on = bandOnly ? ` on ${bandOnly}` : "";
    return {
      x: Math.max(2, Math.min(x + 12, canvas!.clientWidth - 150)),
      y: Math.max(2, y - 50),
      call: entityNames.get(d) ?? `DXCC ${d}`,
      text: st === 2 ? `Confirmed${on}` : st === 1 ? `Worked${on}, not confirmed` : `Not worked${on}`,
    };
  }

  function move(e: PointerEvent) {
    if (drag) {
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (!drag.moved && Math.hypot(dx, dy) < 4) return;
      if (!drag.moved) {
        drag.moved = true;
        dragging = true;
        tip = null;
      }
      const s = scale();
      if (proj === "flat") {
        cLon = drag.lon - dx / s;
        cLat = Math.max(-60, Math.min(75, drag.lat + dy / s));
      } else {
        // Turn the world under the pointer.
        cLon = drag.lon - dx / s / D2R;
        cLat = Math.max(-85, Math.min(85, drag.lat + dy / s / D2R));
      }
      return;
    }
    const h = near(e);
    if (!h?.hit || !canvas) {
      tip = !canvas ? null : layers.grid ? gridTip(e) : layers.dxcc && general ? countryTip(e) : null;
      return;
    }
    const a = h.hit.arc;
    const s = a.spot;
    const dx = a.flip ? a.from! : a.to;
    const way = fromMe(dx[0], dx[1]);
    const what =
      a.kind === "qso"
        ? "Worked"
        : a.kind === "heard"
          ? a.hp
            ? [`heard you on ${a.hp.band || "?"}`, a.hp.mode, `${a.hp.freq_khz.toFixed(1)} kHz`, a.hp.snr != null ? `${a.hp.snr} dB` : "", SOURCE_NAME[a.hp.source]].filter(Boolean).join(" · ")
            : "heard you"
          : [s?.country, s ? `${s.freq_khz.toFixed(1)} kHz` : "", s?.band, a.needed ? "needed" : ""].filter(Boolean).join(" · ");
    const text = way ? `${what}\n${way.deg}° · ${way.km.toLocaleString()} km` : what;
    tip = { x: Math.max(2, Math.min(h.x + 12, canvas.clientWidth - 150)), y: Math.max(2, h.y - 50), call: a.call, text };
  }

  function up(e: PointerEvent) {
    const was = drag;
    drag = null;
    dragging = false;
    if (canvas?.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
    if (was && !was.moved && e.altKey && rotator.status.set_up && canvas) {
      // Alt-click: turn the antenna there.
      const r = canvas.getBoundingClientRect();
      const at = unproject(e.clientX - r.left, e.clientY - r.top);
      const to = at && fromMe(at[1], at[0]);
      if (to) turnTo(to.deg, "map");
      return;
    }
    if (was && !was.moved) {
      const h = near(e);
      if (h?.hit?.arc.spot) onspot?.(h.hit.arc.spot);
    }
  }

  function wheel(e: WheelEvent) {
    // In the side column the wheel scrolls it; Ctrl or Cmd (or a pinch) zooms. A map in its own window always zooms.
    if (!canvas || !(fill || e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    const r = canvas.getBoundingClientRect();
    zoomBy(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0018)), { x: e.clientX - r.left, y: e.clientY - r.top });
  }

  onMount(() => {
    const ro = new ResizeObserver(resize);
    if (canvas) {
      ro.observe(canvas);
      canvas.addEventListener("wheel", wheel, { passive: false });
    }
    resetView();
    api
      .dxccCoords()
      .then((list) => {
        coords = new Map(list.map(([d, la, lo]) => [d, [la, lo] as LL]));
        if (!coords.size) problem = "No country file: Settings, Country file";
        coordsReady = true;
      })
      .catch((e) => (problem = `Can't place countries: ${e}`));
    if (general)
      api
        .dxccEntities()
        .then((list) => (entityNames = new Map(list.map((e) => [e.dxcc, e.name]))))
        .catch(() => {});
    raf = requestAnimationFrame(frame);
    return () => {
      ro.disconnect();
      canvas?.removeEventListener("wheel", wheel);
      cancelAnimationFrame(raf);
    };
  });

  // When the station's square arrives or changes, a map centred on it follows.
  $effect(() => {
    const h = home;
    untrack(() => {
      if (h && proj !== "flat" && zoom === 1) resetView();
    });
  });
</script>

<section class:fill>
  <div class="head">
    <h3>World map</h3>
    <span class="count" title="Arcs on the map now, and spots among them that are a new country">{pictureNote || lookProblem || problem || (live ? `${live} · ${needed} needed` : "")}</span>
    {#if onpopout}<PopOutButton onclick={onpopout} />{/if}
  </div>
  <div class="layers" role="group" aria-label="Map layers">
    <button class="map" onclick={cycleMap} title="Change the map: {PROJS.map((p) => p.name).join(', ')}. Now: {PROJS.find((p) => p.id === proj)?.title}">▦ {PROJS.find((p) => p.id === proj)?.name}</button>
    <button
      class="map"
      onclick={cycleLook}
      title="Change how the Earth looks: {LOOKS.map((l) => l.name).join(', ')}. Now: {LOOKS.find((l) => l.id === look)?.title}. Pictures: NASA Earth Observatory"
      >◐ {LOOKS.find((l) => l.id === look)?.name}</button
    >
    <button class:on={layers.spots} aria-pressed={layers.spots} onclick={() => toggle("spots")} title="Cluster spots: a dot for each station spotted in the last half hour, and an arc for each new one">Spots</button>
    <button class:on={layers.qsos} aria-pressed={layers.qsos} onclick={() => toggle("qsos")} title="An arc from your station for each contact you log">QSOs</button>
    <button class:on={layers.heard} aria-pressed={layers.heard} onclick={() => toggle("heard")} title={heardTitle}>Heard</button>
    <button class:on={layers.log} aria-pressed={layers.log} onclick={() => toggle("log")} title="Every contact in this log, as a dot in its band's colour: at its grid square if it has one, else the middle of its country">Log</button>
    {#if general}<button class:on={layers.dxcc} aria-pressed={layers.dxcc} onclick={() => toggle("dxcc")} title="Colour the land by DXCC entity: confirmed (LoTW or card), worked, or not worked yet. Pick a band below to see it for one band">DXCC</button>{/if}
    <button class:on={layers.grid} aria-pressed={layers.grid} onclick={() => toggle("grid")} title="Grid squares: the Maidenhead fields, the squares when zoomed in, and each square worked or confirmed (LoTW or card) filled in{general ? ', across every log in your database' : ''}. Pick a band below to see it for one band">Grids</button>
    <button class:on={layers.aurora} aria-pressed={layers.aurora} onclick={() => toggle("aurora")} title="The aurora: NOAA's live OVATION forecast of where it can be seen. Paths through it, over the poles, fade and flutter">Aurora</button>
    <button class:on={layers.night} aria-pressed={layers.night} onclick={() => toggle("night")} title="Shade the night side of the world, with the greyline (dawn and dusk) and the sun where it's overhead">Greyline</button>
    <button class:on={layers.ambient} aria-pressed={layers.ambient} onclick={() => toggle("ambient")} title="Between new spots, fly recent ones again so the map keeps moving">Ambient</button>
    <button class:on={layers.toMe && !!home} aria-pressed={layers.toMe} onclick={() => toggle("toMe")} title={layers.toMe ? "Spot arcs run from the DX to your station. Click to draw them from the spotter to the DX instead" : "Spot arcs run from the spotter to the DX. Click to draw them from the DX to your station"}>{layers.toMe ? "To me" : "Spotter"}</button>
    <button class="heardchart" onclick={() => (heardOpen = true)} title="Where you're heard: the stations hearing you by beam heading and distance, from the Reverse Beacon Network and PSK Reporter">◔ Heard chart</button>
    <button class="replay" onclick={replay} title="Fly the last half hour of spots again">▶ Replay</button>
  </div>
  <div class="box">
    <canvas
      bind:this={canvas}
      class:dragging
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
      onpointerleave={() => (tip = null)}
      ondblclick={resetView}
      aria-label="World map: arcs from spotted stations to yours, and from your station to each contact. Drag to move, Ctrl or Cmd and the wheel to zoom, double-click to reset, Alt-click to turn the rotator there."
    ></canvas>
    {#if look === "esri" || look === "esristreet"}
      <!-- Esri asks for its maps' sources to be credited. -->
      <div class="credit">
        {look === "esri" ? "Esri, Maxar, Earthstar Geographics, and the GIS User Community" : "Esri, HERE, Garmin, USGS, NGA, OpenStreetMap contributors"}
      </div>
    {/if}
    {#if layers.aurora}
      <div class="aurorakey" title={auroraNote || "NOAA SWPC's OVATION aurora forecast, the chance of seeing it, fetched every ten minutes"}>
        <i></i>{auroraNote ? "Aurora: not available" : auroraFor ? `Aurora · NOAA forecast ${auroraFor.slice(11, 16)}Z` : "Aurora: fetching…"}
      </div>
    {/if}
    {#if layers.dxcc && general}
      <div class="dxkey" aria-label="DXCC layer key">
        <span><i class="cf"></i>Confirmed {dxccCounts.confirmed}</span>
        <span><i class="wk"></i>Worked {dxccCounts.worked}</span>
        <span><i class="no"></i>Not worked</span>
        {#if bandOnly}<span class="muted">on {bandOnly}</span>{/if}
      </div>
    {/if}
    {#if layers.grid}
      <div class="dxkey" class:above={layers.dxcc && general} aria-label="Grid layer key">
        <span><i class="cf"></i>Squares confirmed {gridCounts.confirmed}</span>
        <span><i class="wk"></i>Worked {gridCounts.worked}</span>
        {#if bandOnly}<span class="muted">on {bandOnly}</span>{/if}
      </div>
    {/if}
    {#if tip}
      <div class="tip" style:left="{tip.x}px" style:top="{tip.y}px"><b>{tip.call}</b><br />{#each tip.text.split("\n") as line}{line}<br />{/each}</div>
    {/if}
    <div class="zoom" role="group" aria-label="Zoom">
      <button onclick={() => zoomBy(1.5)} aria-label="Zoom in" title="Zoom in (or Ctrl or Cmd and the wheel)">+</button>
      <button onclick={() => zoomBy(1 / 1.5)} aria-label="Zoom out" title="Zoom out">−</button>
      <button onclick={savePicture} aria-label="Save the map as a picture" title="Save the map as a picture (PNG), with the time and the key to the colours">⤓</button>
      <button onclick={centreOnMe} disabled={!home} aria-label="Centre on my station" title="Centre on your station">⌖</button>
    </div>
  </div>
  <div class="scrub">
    <button onclick={togglePlay} aria-label={playing ? "Pause" : "Play the history"} title={playing ? "Pause" : "Play back the last hours: spots, contacts and the day and night line"}>{playing ? "❚❚" : "▶"}</button>
    <input
      type="range"
      min={-maxBack}
      max="0"
      step="1"
      value={scrubBack}
      oninput={(e) => {
        playing = false;
        scrubTo(Number(e.currentTarget.value));
      }}
      aria-label="Time: drag back to see the map as it was"
      title="Drag back to see the map as it was, up to six hours (as far as the spots go)"
    />
    <span class="when">{scrubAt === null ? "Live" : `${clock(scrubAt)} · ${backText(scrubBack)}`}</span>
    <button class="sp" onclick={() => (speed = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length])} title="Playback speed: how many times faster than real time">{speed}×</button>
    <button class="live" onclick={goLive} disabled={scrubAt === null} title="Back to now">Live</button>
  </div>
  {#if bandsPresent.length}
    <div class="key" role="group" aria-label="Bands on the map">
      {#each bandsPresent as [b, n] (b)}
        <button class:off={bandOnly && bandOnly !== b} onclick={() => (bandOnly = bandOnly === b ? null : b)} title="{b}: {n} stations. Click to show only this band" aria-pressed={bandOnly === b}>
          <i style:background={BAND_COLORS[b] ?? "var(--accent)"}></i>{b.replace(/m$/, "")}
        </button>
      {/each}
    </div>
  {/if}
</section>
{#if heardOpen}
  <HeardDialog {heard} {home} {call} onclose={() => (heardOpen = false)} />
{/if}

<style>
  section {
    /* The DXCC layer's ordinal steps (one hue, blue): more is brighter on the dark map, darker on the light one. */
    --dxcc-worked: #2a78d6;
    --dxcc-confirmed: #9ec5f4;
    background: var(--panel);
    border: 1px solid var(--border);
    border-top: 2px solid color-mix(in srgb, var(--accent) 55%, var(--border));
    border-radius: var(--radius);
    box-shadow: var(--bevel);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--label);
  }
  .count {
    color: var(--muted);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    margin-right: auto;
  }
  .layers {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .layers button {
    all: unset;
    cursor: pointer;
    font-size: 0.72rem;
    padding: 1px 6px;
    border-radius: 3px;
    color: var(--muted);
  }
  .layers button:hover,
  .layers button:focus-visible {
    background: var(--hover);
    color: var(--fg);
  }
  .layers button.on {
    color: var(--accent);
    box-shadow: inset 0 -1.5px 0 var(--accent);
  }
  .layers .map {
    color: var(--fg);
    border: 1px solid var(--border);
    margin-right: 4px;
  }
  .layers .heardchart {
    margin-left: auto;
  }
  .layers .replay {
    color: var(--accent);
  }
  .scrub {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.72rem;
  }
  .scrub input {
    flex: 1;
    min-width: 0;
    accent-color: var(--accent);
  }
  .scrub button {
    all: unset;
    cursor: pointer;
    color: var(--muted);
    padding: 0 5px;
    border-radius: 3px;
  }
  .scrub button:hover:not(:disabled),
  .scrub button:focus-visible {
    background: var(--hover);
    color: var(--accent);
  }
  .scrub button:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .scrub .when {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    min-width: 6.5rem;
    text-align: right;
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 4px;
  }
  .key button {
    all: unset;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 0.7rem;
    padding: 0 5px;
    border-radius: 3px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .key button:hover,
  .key button:focus-visible {
    background: var(--hover);
    color: var(--fg);
  }
  .key button.off {
    opacity: 0.4;
  }
  .key i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    display: inline-block;
  }
  .box {
    position: relative;
    aspect-ratio: 2 / 1;
    border-radius: var(--radius);
    background: radial-gradient(ellipse at 50% 40%, color-mix(in srgb, var(--readout-bg) 88%, var(--accent)) 0%, var(--readout-bg) 75%);
    border: 1px solid var(--readout-border);
    overflow: hidden;
  }
  /* In a window of its own the map takes whatever room there is. */
  .fill .box {
    aspect-ratio: auto;
    flex: 1;
    min-height: 0;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }
  canvas.dragging {
    cursor: grabbing;
  }
  .zoom {
    position: absolute;
    right: 6px;
    bottom: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .zoom button {
    all: unset;
    box-sizing: border-box;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 4px;
    background: color-mix(in srgb, var(--readout-bg) 85%, transparent);
    border: 1px solid var(--border);
    color: var(--readout-fg);
    font-size: 0.95rem;
    line-height: 1;
    cursor: pointer;
  }
  .zoom button:hover:not(:disabled),
  .zoom button:focus-visible {
    border-color: var(--accent);
    color: var(--accent);
  }
  .zoom button:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .tip {
    position: absolute;
    pointer-events: none;
    background: var(--readout-bg);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 3px 7px;
    font-size: 0.72rem;
    line-height: 1.35;
    color: var(--readout-fg);
    white-space: nowrap;
    z-index: 1;
  }
  .tip b {
    color: #fff;
  }
  .dxkey {
    position: absolute;
    left: 6px;
    bottom: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    padding: 3px 8px;
    font-size: 0.7rem;
    color: var(--fg);
    background: color-mix(in srgb, var(--panel) 82%, transparent);
    border-radius: var(--radius);
    pointer-events: none;
  }
  .dxkey.above {
    bottom: 30px;
  }
  .dxkey i {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-right: 4px;
    vertical-align: -1px;
  }
  .dxkey .cf {
    background: var(--dxcc-confirmed);
  }
  .dxkey .wk {
    background: var(--dxcc-worked);
  }
  .dxkey .no {
    background: color-mix(in srgb, var(--accent) 30%, transparent);
  }
  :global(:root[data-theme="light"]) section {
    --dxcc-worked: #86b6ef;
    --dxcc-confirmed: #1c5cab;
  }
  .credit {
    position: absolute;
    right: 6px;
    bottom: 4px;
    font-size: 0.62rem;
    color: #fff;
    text-shadow: 0 0 3px #000;
    pointer-events: none;
  }
  .aurorakey {
    position: absolute;
    right: 44px;
    bottom: 6px;
    padding: 3px 8px;
    font-size: 0.7rem;
    color: var(--fg);
    background: color-mix(in srgb, var(--panel) 82%, transparent);
    border-radius: var(--radius);
    pointer-events: auto;
  }
  .aurorakey i {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-right: 5px;
    background: #3dff8f;
    box-shadow: 0 0 6px #3dff8f;
    vertical-align: -1px;
  }
</style>
