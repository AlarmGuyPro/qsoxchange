// Awards worked out from the log: what each contact counts for in each award, and how far along you are.
// Pure, so it can be tested on its own (`npm test`); the Awards window turns log rows into AwardContacts.
// Each award's numbers are from its sponsor's published rules: check them before applying.

/** How an award's contact was confirmed. */
export type Source = "lotw" | "card" | "eqsl" | "qrz";
export const SOURCES: { id: Source; name: string }[] = [
  { id: "lotw", name: "LoTW" },
  { id: "card", name: "QSL card" },
  { id: "eqsl", name: "eQSL" },
  { id: "qrz", name: "QRZ.com" },
];

/** Mixed, or one of the classes DXCC and the CQ awards count by. */
export type ModeKey = "all" | "PH" | "CW" | "DG";
export const MODE_KEYS: { key: ModeKey; name: string }[] = [
  { key: "all", name: "Mixed" },
  { key: "PH", name: "Phone" },
  { key: "CW", name: "CW" },
  { key: "DG", name: "Data" },
];

/** A contact as the awards see it. */
export interface AwardContact {
  call: string;
  /** UTC, as the log has it. */
  time: string;
  band: string;
  mode: string;
  cls: "PH" | "CW" | "DG";
  dxcc: number | null;
  /** Continent: NA, SA, EU, AF, AS, OC or AN. */
  cont: string;
  /** CQ zone, 0 if not known. */
  cqz: number;
  /** WPX prefix. */
  prefix: string;
  /** The station's grid locator as logged, any length. */
  grid: string;
  /** A US state or Canadian province, as the contact has it (from an import), or "". */
  state: string;
  /** An IOTA reference (OC-001), or "". */
  iota: string;
  /** The parks the station was in (AU-1961, VKFF-0195), hunted or park-to-park; none for most. */
  parks?: string[];
  /** Who has confirmed it. */
  confirmed: readonly Source[];
  /** The eQSL came from an Authenticity Guaranteed station. */
  eqslAg?: boolean;
}

/** Something an award counts once: a country, a zone, a continent, a prefix, a grid square. */
export interface Unit {
  id: string;
  name: string;
  /** A short label before the name, such as a country's prefix. */
  tag?: string;
}

export interface AwardDef {
  id: string;
  name: string;
  sponsor: string;
  rulesUrl: string;
  /** What a unit is called: "zone", "country". */
  unitName: string;
  unitsName: string;
  /** What a contact counts for (one thing or several), or null if it doesn't. */
  unitOf(c: AwardContact): string | string[] | null;
  /** Every unit there is, where the list is fixed; none where it's open-ended (prefixes, grids). */
  units?: Unit[];
  /** A unit's name where there's no list to look it up in. */
  nameOf?(id: string): string;
  /** The bands shown in the grid. */
  bands: string[];
  /** Counted separately on each band (VUCC): no "any band" total. */
  perBand?: boolean;
  /** Counted by mode class (Phone, CW, Data) as well as mixed. */
  byMode: boolean;
  /** The award's levels, lowest first, for a mode and (for a per-band award) a band. None for a report. */
  levels(mode: ModeKey, band: string): number[];
  /** The confirmations the sponsor accepts. */
  sources: Source[];
  /** An eQSL counts only from an Authenticity Guaranteed station (the WIA's rule). */
  eqslAgOnly?: boolean;
  /** Counted again each calendar year (DX Marathon). */
  yearly?: boolean;
  /** A worked contact counts: no confirmation needed (DX Marathon). */
  workedOnly?: boolean;
  /** Which list the award is shown under ("WIA"): none for the rest. */
  group?: string;
  /** The award's band for a contact's band (all of HF as "HF", say), or null for a band it doesn't count. */
  bandOf?(band: string): string | null;
  /** A unit (a call area) counts only with this many contacts, spread over at least `spread` bands or areas
   * (DXCC entities): Worked All VK Call Areas. */
  quota?(unit: string): Quota;
}

export interface Quota {
  n: number;
  spread?: number;
  by?: "band" | "area";
}

/** 0 not worked, 1 worked, 2 confirmed. */
export type Cell = 0 | 1 | 2;

export interface UnitTally {
  /** Best on any band, and on each band. */
  any: Cell;
  bands: Map<string, Cell>;
  /** The first contact that counted, and the first confirmed one (the one to claim). */
  first: AwardContact;
  proof: AwardContact | null;
  /** The first confirmed contact on each band. */
  bandProof: Map<string, AwardContact>;
  /** For an award with a quota: how far along the unit is, as words ("7 of 10, 2 of 3 bands"), and short ("7/10"). */
  have?: string;
  short?: string;
}

export interface TallyOptions {
  mode: ModeKey;
  /** One mode within the class (FT8), or "" for any. */
  specific?: string;
  sources: readonly Source[];
  /** Only the contacts made in this year (for a yearly award, the year counted), or every year when left out. */
  year?: number | null;
  /** Only the contacts with stations on this continent (NA, EU…), or every continent with "". */
  cont?: string;
  /** The contacts are in time order already (see `byTime`), so they needn't be sorted again for each award. */
  sorted?: boolean;
}

/** Contacts in time order, as `tally` takes them. Sort once and pass `sorted`, when tallying many awards. */
export function byTime(contacts: readonly AwardContact[]): AwardContact[] {
  return [...contacts].sort((a, b) => (a.time < b.time ? -1 : a.time > b.time ? 1 : 0));
}

/** Each unit's best, from the contacts that match the mode. Contacts are taken in time order. */
export function tally(def: AwardDef, contacts: readonly AwardContact[], opts: TallyOptions): Map<string, UnitTally> {
  const out = new Map<string, UnitTally>();
  const valid = def.units ? new Set(def.units.map((u) => u.id)) : null;
  // For an award with a quota: each unit's contacts (a station once per band), worked and confirmed, and the bands
  // or areas they're spread over.
  type Hits = { w: Set<string>; c: Set<string>; ws: Set<string>; cs: Set<string> };
  const hits = new Map<string, Hits>();
  for (const c of opts.sorted ? contacts : byTime(contacts)) {
    if (opts.mode !== "all" && c.cls !== opts.mode) continue;
    if (opts.specific && c.mode.toUpperCase() !== opts.specific) continue;
    if (opts.year != null && Number(c.time.slice(0, 4)) !== opts.year) continue;
    if (opts.cont && c.cont !== opts.cont) continue;
    const band = def.bandOf ? def.bandOf(c.band) : c.band;
    if (band == null) continue;
    const ids = def.unitOf(c);
    if (ids == null) continue;
    const confirmed = def.workedOnly || counted(def, c, opts.sources).length > 0;
    const cell: Cell = confirmed ? 2 : 1;
    for (const id of typeof ids === "string" ? [ids] : ids) {
      if (valid && !valid.has(id)) continue;
      let t = out.get(id);
      if (!t) out.set(id, (t = { any: 0, bands: new Map(), first: c, proof: null, bandProof: new Map() }));
      if (def.quota) {
        let h = hits.get(id);
        if (!h) hits.set(id, (h = { w: new Set(), c: new Set(), ws: new Set(), cs: new Set() }));
        const key = `${c.call}|${band}`;
        const spread = def.quota(id).by === "area" ? String(c.dxcc ?? "") : band;
        h.w.add(key);
        h.ws.add(spread);
        if (confirmed) {
          h.c.add(key);
          h.cs.add(spread);
          t.proof ??= c;
        }
        continue;
      }
      if (cell > t.any) t.any = cell;
      if ((t.bands.get(band) ?? 0) < cell) t.bands.set(band, cell);
      if (confirmed) {
        t.proof ??= c;
        if (!t.bandProof.has(band)) t.bandProof.set(band, c);
      }
    }
  }
  // A quota is met, worked or confirmed, with enough contacts spread widely enough.
  if (def.quota) {
    for (const [id, h] of hits) {
      const q = def.quota(id);
      const met = (n: number, spread: number) => n >= q.n && (!q.spread || spread >= q.spread);
      const t = out.get(id)!;
      t.any = met(h.c.size, h.cs.size) ? 2 : met(h.w.size, h.ws.size) ? 1 : 0;
      const what = q.by === "area" ? "areas" : "bands";
      const n = def.workedOnly ? h.w.size : h.c.size;
      const spread = def.workedOnly ? h.ws.size : h.cs.size;
      t.have = `${n} of ${q.n}${q.spread ? `, ${spread} of ${q.spread} ${what}` : ""}${def.workedOnly ? "" : ` confirmed (${h.w.size} worked)`}`;
      t.short = `${Math.min(n, q.n)}/${q.n}`;
    }
  }
  return out;
}

/** The confirmations of a contact that count: those ticked, and an eQSL only from an AG station where the award says so. */
export function counted(def: AwardDef, c: AwardContact, sources: readonly Source[]): Source[] {
  return c.confirmed.filter((s) => sources.includes(s) && (s !== "eqsl" || !def.eqslAgOnly || !!c.eqslAg));
}

/** A unit's best on a band, or on any band with "". */
export function cellOf(t: UnitTally | undefined, band = ""): Cell {
  if (!t) return 0;
  return band ? (t.bands.get(band) ?? 0) : t.any;
}

export interface Progress {
  worked: number;
  confirmed: number;
  /** The next level not yet reached by confirmed units, or null when they're all reached (or it's a report). */
  next: number | null;
  /** The highest level reached. */
  reached: number | null;
}

/** How many units are worked and confirmed (on a band, for a per-band award), and the next level. */
export function progress(def: AwardDef, tallies: Map<string, UnitTally>, mode: ModeKey, band = ""): Progress {
  let worked = 0;
  let confirmed = 0;
  for (const t of tallies.values()) {
    const c = cellOf(t, band);
    if (c >= 1) worked++;
    if (c === 2) confirmed++;
  }
  const levels = def.levels(mode, band);
  const next = levels.find((l) => l > confirmed) ?? null;
  const reached = [...levels].reverse().find((l) => l <= confirmed) ?? null;
  return { worked, confirmed, next, reached };
}

/** Steps from `from` up to `to`, then on in bigger steps: the endorsements most awards give. */
function steps(start: number, ...runs: [step: number, upTo: number][]): number[] {
  const out = [start];
  let n = start;
  for (const [step, upTo] of runs) {
    while (n + step <= upTo) out.push((n += step));
  }
  return out;
}

/** The 4-character grid square of a locator, or "" if it isn't one. */
export function gridSquare(locator: string): string {
  const g = locator.trim().toUpperCase().slice(0, 4);
  return /^[A-R]{2}[0-9]{2}$/.test(g) ? g : "";
}

const HF = ["160m", "80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m"];
const HF_6 = [...HF, "6m"];
const VUCC_BANDS = ["6m", "2m", "1.25m", "70cm", "33cm", "23cm", "2.3G", "3.4G", "5.7G", "10G"];
/** VUCC's first level on each band, and the step its endorsements go up by. */
const VUCC_LEVELS: Record<string, [number, number]> = {
  "6m": [100, 25],
  "2m": [100, 25],
  "1.25m": [50, 10],
  "70cm": [50, 10],
  "33cm": [25, 5],
  "23cm": [25, 5],
  "2.3G": [10, 5],
  "3.4G": [10, 5],
  "5.7G": [10, 5],
  "10G": [10, 5],
};

/** The 50 states WAS counts. */
const STATES: [string, string][] = [
  ["AL", "Alabama"], ["AK", "Alaska"], ["AZ", "Arizona"], ["AR", "Arkansas"], ["CA", "California"], ["CO", "Colorado"],
  ["CT", "Connecticut"], ["DE", "Delaware"], ["FL", "Florida"], ["GA", "Georgia"], ["HI", "Hawaii"], ["ID", "Idaho"],
  ["IL", "Illinois"], ["IN", "Indiana"], ["IA", "Iowa"], ["KS", "Kansas"], ["KY", "Kentucky"], ["LA", "Louisiana"],
  ["ME", "Maine"], ["MD", "Maryland"], ["MA", "Massachusetts"], ["MI", "Michigan"], ["MN", "Minnesota"], ["MS", "Mississippi"],
  ["MO", "Missouri"], ["MT", "Montana"], ["NE", "Nebraska"], ["NV", "Nevada"], ["NH", "New Hampshire"], ["NJ", "New Jersey"],
  ["NM", "New Mexico"], ["NY", "New York"], ["NC", "North Carolina"], ["ND", "North Dakota"], ["OH", "Ohio"], ["OK", "Oklahoma"],
  ["OR", "Oregon"], ["PA", "Pennsylvania"], ["RI", "Rhode Island"], ["SC", "South Carolina"], ["SD", "South Dakota"], ["TN", "Tennessee"],
  ["TX", "Texas"], ["UT", "Utah"], ["VT", "Vermont"], ["VA", "Virginia"], ["WA", "Washington"], ["WV", "West Virginia"],
  ["WI", "Wisconsin"], ["WY", "Wyoming"],
];
const STATE_CODES = new Set(STATES.map(([c]) => c));
/** DXCC entities WAS counts: the USA, Alaska and Hawaii. */
const USA = 291;
const ALASKA = 6;
const HAWAII = 110;

/** The state a contact counts for in WAS: Alaska and Hawaii by their DXCC entity, the rest by the contact's state. */
export function wasState(c: AwardContact): string | null {
  if (c.dxcc === ALASKA) return "AK";
  if (c.dxcc === HAWAII) return "HI";
  if (c.dxcc !== USA) return null;
  // Washington, DC counts for Maryland.
  const s = c.state === "DC" ? "MD" : c.state;
  return STATE_CODES.has(s) && s !== "AK" && s !== "HI" ? s : null;
}

export const CONTINENTS: Unit[] = [
  { id: "NA", name: "North America" },
  { id: "SA", name: "South America" },
  { id: "EU", name: "Europe" },
  { id: "AF", name: "Africa" },
  { id: "AS", name: "Asia" },
  { id: "OC", name: "Oceania" },
];

/** The awards, given the current DXCC entities (from the country file). */
export function awardDefs(
  entities: readonly { dxcc: number; name: string; prefix: string; cont?: string }[],
  /** `vk`: the station is in Australia (its own rules for some WIA awards). */
  opts: { vk?: boolean } = {},
): AwardDef[] {
  const dxccUnits = entities.map((e) => ({ id: String(e.dxcc), name: e.name, tag: e.prefix }));
  return [...ownAwards(dxccUnits), ...wiaAwards(entities, dxccUnits, !!opts.vk)];
}

function ownAwards(dxccUnits: Unit[]): AwardDef[] {
  return [
    {
      id: "dxcc",
      name: "DXCC",
      sponsor: "ARRL",
      rulesUrl: "https://www.arrl.org/dxcc-rules",
      unitName: "country",
      unitsName: "countries",
      unitOf: (c) => (c.dxcc != null ? String(c.dxcc) : null),
      units: dxccUnits,
      bands: HF_6,
      byMode: true,
      levels: () => {
        const top = dxccUnits.length;
        return [...steps(100, [50, 250], [25, 300], [5, top - 9]), ...(top > 9 ? [top - 9, top] : [])].filter(
          (n, i, a) => a.indexOf(n) === i,
        );
      },
      sources: ["lotw", "card"],
    },
    {
      id: "waz",
      name: "CQ WAZ",
      sponsor: "CQ",
      rulesUrl: "https://cq-amateur-radio.com/cq_awards/cq_waz_awards/index_cq_waz_award.html",
      unitName: "zone",
      unitsName: "zones",
      unitOf: (c) => (c.cqz >= 1 && c.cqz <= 40 ? String(c.cqz) : null),
      units: Array.from({ length: 40 }, (_, i) => ({ id: String(i + 1), name: `CQ zone ${i + 1}` })),
      bands: HF_6,
      byMode: true,
      levels: () => [40],
      sources: ["lotw", "card"],
    },
    {
      id: "wac",
      name: "Worked All Continents",
      sponsor: "IARU",
      rulesUrl: "https://www.iaru.org/on-the-air/wac-award/",
      unitName: "continent",
      unitsName: "continents",
      unitOf: (c) => c.cont || null,
      units: CONTINENTS,
      bands: [...HF_6, "2m"],
      byMode: true,
      levels: () => [6],
      sources: ["lotw", "card"],
    },
    {
      id: "wpx",
      name: "CQ WPX",
      sponsor: "CQ",
      rulesUrl: "https://cq-amateur-radio.com/cq_awards/cq_wpx_awards/index_cq_wpx_award.html",
      unitName: "prefix",
      unitsName: "prefixes",
      unitOf: (c) => c.prefix || null,
      nameOf: (id) => id,
      bands: HF_6,
      byMode: true,
      levels: (mode) => steps(mode === "all" ? 400 : 300, [50, 1000], [100, 5000]),
      sources: ["lotw", "card"],
    },
    {
      id: "was",
      name: "Worked All States",
      sponsor: "ARRL",
      rulesUrl: "https://www.arrl.org/was",
      unitName: "state",
      unitsName: "states",
      unitOf: wasState,
      units: STATES.map(([id, name]) => ({ id, name, tag: id })),
      bands: [...HF_6, "2m"],
      byMode: true,
      levels: () => [50],
      sources: ["lotw", "card"],
    },
    {
      id: "iota",
      name: "IOTA",
      sponsor: "IOTA",
      rulesUrl: "https://www.iota-world.org/",
      unitName: "island group",
      unitsName: "island groups",
      unitOf: (c) => c.iota || null,
      nameOf: (id) => id,
      bands: HF_6,
      byMode: false,
      levels: () => [100, 200, 300, 400, 500, 600, 700, 750],
      sources: ["card"],
    },
    {
      id: "marathon",
      name: "DX Marathon",
      sponsor: "CQ",
      rulesUrl: "https://www.dxmarathon.com/",
      unitName: "country or zone",
      unitsName: "countries and zones",
      unitOf: (c) => {
        const out: string[] = [];
        if (c.dxcc != null) out.push(`C${c.dxcc}`);
        if (c.cqz >= 1 && c.cqz <= 40) out.push(`Z${c.cqz}`);
        return out;
      },
      units: [
        ...dxccUnits.map((u) => ({ ...u, id: `C${u.id}` })),
        ...Array.from({ length: 40 }, (_, i) => ({ id: `Z${i + 1}`, name: `CQ zone ${i + 1}`, tag: "Zone" })),
      ],
      bands: HF_6,
      byMode: false,
      levels: () => [],
      sources: [],
      yearly: true,
      workedOnly: true,
    },
    {
      id: "potahunter",
      name: "POTA parks hunted",
      sponsor: "POTA",
      rulesUrl: "https://docs.pota.app/docs/awards.html",
      unitName: "park",
      unitsName: "parks",
      unitOf: (c) => (c.parks ?? []).filter((p) => !isWwffRef(p) && !isAusParksRef(p)),
      nameOf: (id) => id,
      bands: [...HF_6, "2m"],
      byMode: false,
      levels: () => [10, 25, 50, 100, 200, 300, 400, 500, 750, 1000],
      sources: [],
      workedOnly: true,
    },
    {
      id: "wwffhunter",
      name: "WWFF references hunted",
      sponsor: "WWFF",
      rulesUrl: "https://wwff.co/awards/",
      unitName: "reference",
      unitsName: "references",
      unitOf: (c) => (c.parks ?? []).filter(isWwffRef),
      nameOf: (id) => id,
      bands: [...HF_6, "2m"],
      byMode: false,
      // VKFF's first hunter award is at 10; WWFF's at 44.
      levels: () => [10, 44, 100, 200, 300, 400, 500, 1000],
      sources: [],
      workedOnly: true,
    },
    {
      id: "ausparkshunter",
      name: "AUSParks parks hunted",
      sponsor: "AUSParks",
      rulesUrl: "https://ausparks.com/rules.php",
      unitName: "park",
      unitsName: "parks",
      unitOf: (c) => (c.parks ?? []).filter(isAusParksRef),
      nameOf: (id) => id,
      bands: [...HF_6, "2m"],
      byMode: false,
      // AUSParks counts each park once; its levels aren't published yet, so these are milestones.
      levels: () => [10, 25, 50, 100, 200, 300, 500, 1000],
      sources: [],
      workedOnly: true,
    },
    {
      id: "vucc",
      name: "VUCC",
      sponsor: "ARRL",
      rulesUrl: "https://www.arrl.org/vucc",
      unitName: "grid square",
      unitsName: "grid squares",
      unitOf: (c) => gridSquare(c.grid) || null,
      nameOf: (id) => id,
      bands: VUCC_BANDS,
      perBand: true,
      byMode: false,
      levels: (_mode, band) => {
        const l = VUCC_LEVELS[band];
        return l ? steps(l[0], [l[1], l[0] * 20]) : [];
      },
      sources: ["lotw", "card"],
    },
    {
      id: "grids",
      name: "Grid squares",
      sponsor: "Report",
      rulesUrl: "",
      unitName: "grid square",
      unitsName: "grid squares",
      unitOf: (c) => gridSquare(c.grid) || null,
      nameOf: (id) => id,
      bands: [...HF_6, "2m", "70cm"],
      byMode: true,
      levels: () => [],
      sources: ["lotw", "card", "eqsl", "qrz"],
    },
  ];
}

// ── The Wireless Institute of Australia's awards ──────────────────────────────────────────────────────────────────
// From the WIA DX Awards pages (wia.org.au/members/wiadxawards). The WIA checks claims through its online awards
// system, from LoTW, QSL cards and eQSLs from Authenticity Guaranteed stations.

const WIA = "https://www.wia.org.au/members/wiadxawards/";
/** DXCC entities: Australia, and its external territories and Antarctica, where VK calls are. */
const AUSTRALIA = 150;
const ANTARCTICA = 13;
const VK_ENTITIES = new Set([AUSTRALIA, 189, 147, 35, 38, 303, 171, 111, 153, ANTARCTICA]);
const VK_CALL = /^(VK|AX|VI)(\d)/;

/** A VK station's call area (VK0 to VK9), from its call, for a station in Australia or its territories. */
export function vkArea(c: AwardContact): string | null {
  const m = VK_CALL.exec(c.call.toUpperCase());
  return m && c.dxcc != null && VK_ENTITIES.has(c.dxcc) ? `VK${m[2]}` : null;
}

/** 6 m and up. */
export function isVhf(band: string): boolean {
  const m = /^([\d.]+)(mm|cm|m|G)$/.exec(band);
  if (!m) return false;
  const v = Number(m[1]);
  return m[2] === "m" ? v <= 6 : true;
}

/** The WIA Grid Square award's band groups: all of HF together, then 6 m, 2 m, 70 cm, 23 cm and 13 cm and up. */
function wiaGridBand(band: string): string | null {
  if (HF.includes(band)) return "HF";
  if (band === "6m" || band === "2m" || band === "70cm") return band;
  if (band === "23cm" || band === "1.2G") return "23cm";
  return isVhf(band) && band !== "4m" && band !== "1.25m" && band !== "33cm" ? "13cm+" : null;
}
const WIA_GRID_NEEDED: Record<string, number> = { HF: 100, "6m": 50, "2m": 30, "70cm": 25, "23cm": 10, "13cm+": 5 };

/** The 56 IOTA groups the WIA's Islands of Australia counts. */
export const VK_ISLANDS = [
  "AN-003", "AN-005", "AN-016", "OC-001", "OC-002", "OC-003", "OC-004", "OC-005", "OC-006", "OC-007", "OC-071", "OC-072",
  "OC-136", "OC-137", "OC-138", "OC-139", "OC-140", "OC-141", "OC-142", "OC-154", "OC-160", "OC-164", "OC-170", "OC-171",
  "OC-172", "OC-173", "OC-183", "OC-185", "OC-187", "OC-193", "OC-194", "OC-195", "OC-196", "OC-198", "OC-199", "OC-206",
  "OC-211", "OC-212", "OC-214", "OC-216", "OC-220", "OC-223", "OC-227", "OC-228", "OC-229", "OC-230", "OC-233", "OC-234",
  "OC-243", "OC-251", "OC-255", "OC-261", "OC-265", "OC-266", "OC-267", "OC-294",
];

const CALL_AREAS: Unit[] = [
  { id: "VK0", name: "Antarctica, Heard and Macquarie" },
  { id: "VK1", name: "Australian Capital Territory" },
  { id: "VK2", name: "New South Wales" },
  { id: "VK3", name: "Victoria" },
  { id: "VK4", name: "Queensland" },
  { id: "VK5", name: "South Australia" },
  { id: "VK6", name: "Western Australia" },
  { id: "VK7", name: "Tasmania" },
  { id: "VK8", name: "Northern Territory" },
  { id: "VK9", name: "External territories" },
].map((u) => ({ ...u, tag: u.id }));

function wiaAwards(entities: readonly { dxcc: number; cont?: string }[], dxccUnits: Unit[], vk: boolean): AwardDef[] {
  const top = dxccUnits.length;
  const oceania = new Set(entities.filter((e) => e.cont === "OC").map((e) => String(e.dxcc)));
  const oceaniaUnits = dxccUnits.filter((u) => oceania.has(u.id));
  const wia = (d: Omit<AwardDef, "sponsor" | "group" | "sources"> & { sources?: Source[] }): AwardDef => ({
    sponsor: "WIA",
    group: "WIA",
    sources: ["lotw", "card", "eqsl"],
    eqslAgOnly: true,
    ...d,
  });
  return [
    wia({
      id: "wiadxcc",
      name: "WIA DXCC",
      rulesUrl: `${WIA}dxccopen/`,
      unitName: "country",
      unitsName: "countries",
      unitOf: (c) => (c.dxcc != null ? String(c.dxcc) : null),
      units: dxccUnits,
      bands: HF_6,
      byMode: true,
      // 100, every 25 to 325, then every one, to the Honour Roll (nine short of all) and Excellence (all).
      levels: () => [...new Set([...steps(100, [25, 325]), ...Array.from({ length: Math.max(0, top - 9 - 325) }, (_, i) => 326 + i), top - 9, top])].filter((n) => n > 0 && n <= top),
    }),
    wia({
      id: "wiaoceania",
      name: "WIA Oceania",
      rulesUrl: `${WIA}oceania/`,
      unitName: "country",
      unitsName: "Oceania countries",
      unitOf: (c) => (c.dxcc != null && oceania.has(String(c.dxcc)) ? String(c.dxcc) : null),
      units: oceaniaUnits,
      bands: HF_6,
      byMode: true,
      levels: () => [...new Set([25, 30, 35, 40, 45, 50, 55, 57, oceaniaUnits.length])].filter((n) => n <= oceaniaUnits.length).sort((a, b) => a - b),
    }),
    wia({
      id: "wiawavkcahf",
      name: "Worked All VK Call Areas (HF)",
      rulesUrl: `${WIA}wavkcahf`,
      unitName: "call area",
      unitsName: "call areas",
      unitOf: (c) => (HF.includes(c.band) ? vkArea(c) : null),
      units: CALL_AREAS,
      bands: [],
      byMode: false,
      levels: () => [CALL_AREAS.length],
      // In Australia: more contacts, on more bands or from more areas; from overseas, fewer.
      quota: (a): Quota =>
        vk
          ? a === "VK0"
            ? { n: 3, spread: 2, by: "area" }
            : a === "VK9"
              ? { n: 4, spread: 3, by: "area" }
              : ["VK1", "VK7", "VK8"].includes(a)
                ? { n: 3, spread: 2, by: "band" }
                : { n: 10, spread: 3, by: "band" }
          : ["VK0", "VK1", "VK8", "VK9"].includes(a)
            ? { n: 1 }
            : { n: 3 },
    }),
    wia({
      id: "wiawavkcavhf",
      name: "Worked All VK Call Areas (VHF)",
      rulesUrl: `${WIA}wavkcavhf`,
      unitName: "call area",
      unitsName: "call areas",
      unitOf: (c) => (isVhf(c.band) ? vkArea(c) : null),
      units: CALL_AREAS,
      bands: [],
      byMode: false,
      levels: () => [CALL_AREAS.length],
      quota: (a): Quota => (["VK2", "VK3", "VK4", "VK5", "VK6"].includes(a) ? { n: 3 } : { n: 1 }),
    }),
    wia({
      id: "wiawasvhf",
      name: "Worked All States (VHF)",
      rulesUrl: `${WIA}wasvhf`,
      unitName: "state",
      unitsName: "states and territories",
      unitOf: (c) => {
        const a = isVhf(c.band) && c.dxcc === AUSTRALIA ? vkArea(c) : null;
        return a && a !== "VK0" && a !== "VK9" ? a : null;
      },
      units: CALL_AREAS.filter((u) => u.id !== "VK0" && u.id !== "VK9"),
      bands: ["6m", "2m", "70cm", "23cm"],
      byMode: false,
      levels: () => [8],
    }),
    wia({
      id: "wiaislands",
      name: "Islands of Australia",
      rulesUrl: `${WIA}islandsofaustralia/`,
      unitName: "island group",
      unitsName: "island groups",
      // Antarctica (AN-016) counts only from a station on a VK, AX or VI call.
      unitOf: (c) => (VK_ISLANDS.includes(c.iota) && (c.iota !== "AN-016" || /^(VK|AX|VI)/.test(c.call.toUpperCase())) ? c.iota : null),
      units: VK_ISLANDS.map((id) => ({ id, name: id })),
      bands: HF_6,
      byMode: false,
      levels: () => [20, 25, 30, 35, 40, 45, 50, 56],
    }),
    wia({
      id: "wiagrid",
      name: "WIA Grid Square",
      rulesUrl: `${WIA}gridsquare/`,
      unitName: "grid square",
      unitsName: "grid squares",
      unitOf: (c) => gridSquare(c.grid) || null,
      nameOf: (id) => id,
      bandOf: wiaGridBand,
      bands: Object.keys(WIA_GRID_NEEDED),
      perBand: true,
      byMode: false,
      levels: (_mode, band) => (WIA_GRID_NEEDED[band] ? [WIA_GRID_NEEDED[band]] : []),
    }),
    wia({
      id: "wiavhfcc",
      name: "VHF Century Club",
      rulesUrl: `${WIA}vhfcc/`,
      unitName: "station",
      unitsName: "stations",
      unitOf: (c) => (isVhf(c.band) ? c.call.toUpperCase() : null),
      nameOf: (id) => id,
      bands: ["6m", "2m", "70cm", "23cm"],
      byMode: false,
      levels: () => [100],
    }),
    wia({
      id: "wia50",
      name: "Fifty on 50",
      rulesUrl: `${WIA}FiftyOn50/`,
      unitName: "country",
      unitsName: "countries on 6 m",
      unitOf: (c) => (c.band === "6m" && c.dxcc != null ? String(c.dxcc) : null),
      units: dxccUnits,
      bands: ["6m"],
      byMode: false,
      levels: () => [50],
    }),
    wia({
      id: "wiaantarctic",
      name: "WIA Antarctic",
      rulesUrl: `${WIA}antarctic/`,
      unitName: "station",
      unitsName: "Antarctic stations",
      unitOf: (c) => (c.dxcc === ANTARCTICA ? c.call.toUpperCase() : null),
      nameOf: (id) => id,
      bands: HF_6,
      byMode: false,
      levels: () => [10],
    }),
  ];
}

/** A WWFF reference (VKFF-0195, KFF-1234): its prefix ends in FF. The rest are POTA parks. */
const isWwffRef = (ref: string) => /^[A-Z0-9]{1,2}FF-/.test(ref);
const isAusParksRef = (ref: string) => /^AUS-/.test(ref);

/** The units to list: the award's own, or for an open-ended one, those in the tally, in order. */
export function unitsOf(def: AwardDef, tallies: Map<string, UnitTally>): Unit[] {
  if (def.units) return def.units;
  return [...tallies.keys()].sort().map((id) => ({ id, name: def.nameOf?.(id) ?? id }));
}

/** One line of a claim: a confirmed unit and the contact that confirms it. */
export interface Claim {
  unit: Unit;
  contact: AwardContact;
  /** Which of the accepted confirmations it has. */
  by: Source[];
}

/** The confirmed units and the contact to claim each with: on a band, or the first on any band. */
export function claims(def: AwardDef, tallies: Map<string, UnitTally>, sources: readonly Source[], band = ""): Claim[] {
  const out: Claim[] = [];
  for (const unit of unitsOf(def, tallies)) {
    const t = tallies.get(unit.id);
    const contact = band ? t?.bandProof.get(band) : t?.proof;
    if (contact) out.push({ unit, contact, by: counted(def, contact, sources) });
  }
  return out;
}

/** A claim list as CSV, for a spreadsheet or an award application. */
export function claimsCsv(def: AwardDef, list: readonly Claim[]): string {
  const cell = (s: string) => (/[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s);
  const names = Object.fromEntries(SOURCES.map((s) => [s.id, s.name]));
  const lines = [[def.unitName[0].toUpperCase() + def.unitName.slice(1), "Name", "Call", "Date", "Time", "Band", "Mode", "Confirmed by"]];
  for (const c of list) {
    const [date, time] = [c.contact.time.slice(0, 10), c.contact.time.slice(11, 16)];
    lines.push([c.unit.tag ?? c.unit.id, c.unit.name, c.contact.call, date, time, c.contact.band, c.contact.mode, c.by.map((s) => names[s]).join(" + ")]);
  }
  return lines.map((l) => l.map(cell).join(",")).join("\n") + "\n";
}
