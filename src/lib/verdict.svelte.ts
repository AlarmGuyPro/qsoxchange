// A verdict for any station on the air, from the log, the awards, the chase list and where you are.
import { api, modeClass, type DxccEntity, type QsoRow } from "./api";
import { awardDefs, byTime, tally, type AwardContact } from "./awards";
import { wpxPrefix } from "./callsign";
import { locatorToLatLon } from "./contestinfo";
import { path } from "./geo";
import { needIndex } from "./needed.svelte";
import { chased } from "./chase.svelte";
import { awardNews, verdictOf, type AwardsWorked, type Verdict } from "./verdict";

let entities = $state.raw<DxccEntity[]>([]);
let coords = $state.raw<Map<number, [number, number]>>(new Map());
let asked = false;

/** The country list and where each country is: read once. */
export function loadVerdictData() {
  if (asked) return;
  asked = true;
  api.dxccEntities().then((e) => (entities = e)).catch(() => (asked = false));
  api.dxccCoords().then((c) => (coords = new Map(c.map(([d, lat, lon]) => [d, [lat, lon]])))).catch(() => (asked = false));
}

const confirmations = (r: QsoRow): AwardContact["confirmed"] => {
  const out: ("lotw" | "card" | "eqsl" | "qrz")[] = [];
  if (r.lotw_rcvd.toUpperCase() === "Y") out.push("lotw");
  if (r.qsl_rcvd.toUpperCase() === "Y") out.push("card");
  if (r.eqsl_rcvd.toUpperCase() === "Y") out.push("eqsl");
  if (r.qrz_confirmed) out.push("qrz");
  return out;
};

const awardsCache = new WeakMap<readonly QsoRow[], { entities: DxccEntity[]; vk: boolean; worked: AwardsWorked }>();

/** Each award's units worked in this log, as the Awards window counts them (this year, for a yearly one). */
function awardsWorked(qsos: readonly QsoRow[], myCall: string): AwardsWorked {
  const vk = /^(VK|AX|VI)\d/i.test(myCall.trim());
  const hit = awardsCache.get(qsos);
  if (hit && hit.entities === entities && hit.vk === vk) return hit.worked;
  const contacts = byTime(
    qsos
      .filter((r) => !r.qtc)
      .map((r) => ({
        call: r.call,
        time: r.time,
        band: r.band,
        mode: r.mode.toUpperCase(),
        cls: modeClass(r.mode.toUpperCase()),
        dxcc: r.dxcc ?? null,
        cont: r.cont ?? "",
        cqz: r.cqz ?? 0,
        prefix: wpxPrefix(r.call),
        grid: r.rcvd_locator,
        state: r.state ?? "",
        iota: r.iota ?? "",
        confirmed: confirmations(r),
        eqslAg: !!r.eqsl_ag,
      })),
  );
  const year = new Date().getUTCFullYear();
  const worked = entities.length
    ? awardDefs(entities, { vk })
        .filter((d) => d.id !== "dxcc")
        .map((def) => ({
          def,
          units: new Set(tally(def, contacts, { mode: "all", sources: def.sources, year: def.yearly ? year : null, sorted: true }).keys()),
        }))
    : [];
  awardsCache.set(qsos, { entities, vk, worked });
  return worked;
}

export interface OnAir {
  call: string;
  dxcc?: number | null;
  band: string | null | undefined;
  mode: string | null | undefined;
  cont?: string | null;
  cqz?: number | null;
  country?: string | null;
}

/** What `s` is worth to you. `general`: an everyday log, where the chase list and the awards count. */
export function stationVerdict(s: OnAir, qsos: readonly QsoRow[], opts: { general: boolean; myCall: string; locator: string }): Verdict {
  const ix = needIndex(qsos);
  const chase = opts.general ? chased(ix, s.call, s.dxcc, s.band) : null;
  const newCountry = s.dxcc != null && !ix.dxcc.has(s.dxcc) ? (entities.find((e) => e.dxcc === s.dxcc)?.name ?? s.country ?? null) : null;
  const awards = opts.general
    ? awardNews(
        awardsWorked(qsos, opts.myCall),
        {
          call: s.call,
          time: new Date().toISOString(),
          band: s.band ?? "",
          mode: (s.mode ?? "").toUpperCase(),
          cls: modeClass((s.mode ?? "").toUpperCase()),
          dxcc: s.dxcc ?? null,
          cont: s.cont ?? "",
          cqz: s.cqz ?? 0,
          prefix: wpxPrefix(s.call),
          grid: "",
          state: "",
          iota: "",
          confirmed: [],
        },
        newCountry,
      )
    : [];
  const home = locatorToLatLon(opts.locator);
  const there = s.dxcc != null ? coords.get(s.dxcc) : undefined;
  const p = home && there ? path(home, { lat: there[0], lon: there[1] }) : null;
  return verdictOf({ call: s.call, dxcc: s.dxcc, band: s.band, mode: s.mode }, ix, {
    chase: chase?.name ?? null,
    awards,
    heading: p ? { short: p.shortBearing, long: p.longBearing, km: p.shortKm } : null,
  });
}
