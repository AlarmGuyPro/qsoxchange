import type { ContestDef } from "./api";

/** Hints for the exchange you send, by the contest's number rules. */
export const sentHint: Record<string, string> = {
  cq_zone: "CQ zone, 1 to 40",
  arrl_dx: "State, or power",
  sweepstakes: "A 72 CT",
  jidx: "Prefecture 01-50, or CQ zone",
  age: "Your age, 2 digits",
  cq160: "State, or CQ zone",
  iaru: "ITU zone, or society",
  arrl10: "State (W/VE/XE only)",
  field_day: "3A CT",
  cwt: "NAME 1234",
  naqp: "Your name, and your state, province or prefix in North America (TREY CA)",
  alara: "Your name, and ALARA if you're a member, otherwise YL or OM (JENNY YL)",
  iota: "Your IOTA ref, or empty",
  yudx: "Your county (YU/YT stations only)",
  pota: "AU-1961, VKFF-0195",
  sota: "W4C/CM-001",
  cq_ww_rtty: "CQ zone, and state if W/VE (05 MA)",
  home: "Your code (home stations only)",
};

/** Park references in their usual form, as they're logged: "vkff0195, au1961" gives ["VKFF-0195", "AU-1961"].
 * One that isn't a reference is kept as typed (in capitals). */
/** A ZLOTA reference (ontheair.nz) in its usual form: ZLP/WC-0145 (a park), ZLI/OT-038 (an island), ZLH/BP-029 (a hut),
 * ZLB/XX-001 (a lighthouse), ZLV/ROT-002 (a volcano), ZLL/0228 (a lake); null if it isn't one. */
export function zlotaRef(text: string): string | null {
  const t = text.replace(/\s+/g, "").toUpperCase();
  const lake = /^ZLL\/(\d{3,4})$/.exec(t);
  if (lake) return `ZLL/${lake[1]}`;
  const m = /^ZL([PIHBV])\/([A-Z]{2,3})-?(\d{3,4})$/.exec(t);
  return m ? `ZL${m[1]}/${m[2]}-${m[3]}` : null;
}

/** A WWBOTA bunker in its usual form, B/G-2055 (B, the national scheme's prefix, four digits); null if it isn't one. */
export function bunkerRef(text: string): string | null {
  const m = /^B\/((?=[A-Z0-9]*[A-Z])[A-Z0-9]{1,3})-?(\d{4})$/.exec(text.replace(/\s+/g, "").toUpperCase());
  return m ? `B/${m[1]}-${m[2]}` : null;
}

export function parkRefs(text: string): string[] {
  const one = (s: string) => {
    const t = s.replace(/\s+/g, "").toUpperCase();
    // A SiOTA silo: VK-YND2, typed vkynd2 too.
    const silo = /^VK-?([A-Z]{3}\d)$/.exec(t);
    if (silo) return `VK-${silo[1]}`;
    const m = /^([A-Z0-9]{1,4}?)-?(\d{4,5})$/.exec(t);
    return m && /[A-Z]/.test(m[1]) ? `${m[1]}-${m[2]}` : null;
  };
  // ZLOTA's and WWBOTA's references have a slash of their own: a slash only separates the others (US-1234/US-5678).
  const parts = text
    .split(/[,; ]+/)
    .filter(Boolean)
    .flatMap((p) => (zlotaRef(p) || bunkerRef(p) ? [p] : p.split("/").filter(Boolean)));
  const refs = parts.map((p) => zlotaRef(p) ?? bunkerRef(p) ?? one(p));
  if (refs.every(Boolean)) return refs as string[];
  // "VK 0123": a space inside one reference.
  const whole = one(text);
  return whole ? [whole] : parts.map((p) => p.toUpperCase());
}

/** A SOTA summit reference, W4C/CM-001: the association, a slash, the region and the summit's three-digit number. */
export const SUMMIT_REF = /^(?=[A-Z0-9]*[A-Z])[A-Z0-9]{1,4}\/[A-Z][A-Z0-9]-?\d{3}$/;

/** A summit reference in its usual form (w4c/cm001 becomes W4C/CM-001), or null if it isn't one. */
export function summitRef(text: string): string | null {
  const s = text.replace(/\s+/g, "").toUpperCase();
  // A ZLOTA hut or island (ZLH/WK-008) is written as a summit is, but isn't one: NZ's SOTA associations are ZL1, ZL3…
  if (zlotaRef(s)) return null;
  if (!SUMMIT_REF.test(s)) return null;
  const m = s.match(/^(.+\/[A-Z0-9]{2})-?(\d{3})$/);
  return m ? `${m[1]}-${m[2]}` : null;
}

/** A WWFF reference (VKFF-0195, KFF-1234): one whose prefix ends in FF. The rest are POTA parks, but for AUSParks'. */
export const isWwff = (ref: string) => /^[A-Z0-9]{1,2}FF-?\d/.test(ref.toUpperCase());

/** An AUSParks reference (AUS-0133): Australia's own park program, from 1 January 2027. POTA's are AU-. */
export const isAusParks = (ref: string) => /^AUS-?\d/.test(ref.toUpperCase());

/** A SiOTA silo (VK-YND2): Silos on the Air, Australia's wheat-belt silos. Logged beside parks, often with one. */
export const isSiota = (ref: string) => /^VK-?[A-Z]{3}\d$/.test(ref.toUpperCase());

/** A ZLOTA place (ZLP/WC-0145, ZLH/BP-029): New Zealand's parks, islands, huts, lakes, lighthouses and volcanoes. */
export const isZlota = (ref: string) => zlotaRef(ref) === ref.toUpperCase();

/** A WWBOTA bunker (B/G-2055). */
export const isWwbota = (ref: string) => bunkerRef(ref) === ref.toUpperCase();

/** The contacts a ZLOTA place needs to count (ontheair.nz's rules): one for a hut or an island, two for a lake, four for a
 * park, a lighthouse or a volcano. */
export const zlotaNeeded = (ref: string) => (/^ZL[HI]\//i.test(ref) ? 1 : /^ZLL\//i.test(ref) ? 2 : 4);

/** A park reference's program. */
export const parkProgram = (ref: string): "POTA" | "WWFF" | "AUSPARKS" | "SIOTA" | "ZLOTA" | "WWBOTA" =>
  isZlota(ref) ? "ZLOTA" : isWwbota(ref) ? "WWBOTA" : isSiota(ref) ? "SIOTA" : isAusParks(ref) ? "AUSPARKS" : isWwff(ref) ? "WWFF" : "POTA";

/** A program's name as shown. */
export const programName = (p: string) =>
  p === "SIOTA" ? "SiOTA" : p === "AUSPARKS" ? "AUSParks" : p === "WWFF" ? "WWFF (VKFF)" : p === "ZLOTA" ? "ZLOTA" : p === "WWBOTA" ? "WWBOTA" : "POTA";

/** A park reference: POTA's (US-1234) or WWFF's (VKFF-0195), a prefix of up to four letters and digits, and four or
 * five digits; or a SiOTA silo's (VK-YND2), VK and the silo's three letters and state digit. */
export const PARK_REF =
  /^(?:(?=[A-Z0-9]*[A-Z])[A-Z0-9]{1,4}-?\d{4,5}|VK-?[A-Z]{3}\d|ZL[PIHBV]\/[A-Z]{2,3}-?\d{3,4}|ZLL\/\d{3,4}|B\/(?=[A-Z0-9]*[A-Z])[A-Z0-9]{1,3}-?\d{4})$/;

/** What's wrong with the exchange you send, if anything. The full lists of states and
 * sections are checked on the received side; here only the shape is. */
export function sentNumberProblem(contest: ContestDef, value: string): string | null {
  const v = value.trim().replace(/\s+/g, " ").toUpperCase();
  const label = contest.number_label.toLowerCase();
  switch (contest.number_rules) {
    case "cq_zone": {
      const z = Number(v);
      return /^\d{1,2}$/.test(v) && z >= 1 && z <= 40 ? null : "Enter your CQ zone, from 1 to 40.";
    }
    case "arrl_dx":
      return /^[A-Z]{2}$/.test(v) || /^\d{1,4}$/.test(v) || v === "KW"
        ? null
        : "Enter your state or province (like CT), or your power in watts if you're outside the 48 states and Canada.";
    case "jidx":
      // A Japanese station sends its prefecture (1 to 50); everyone else their CQ zone (1 to 40).
      return /^\d{1,2}$/.test(v) && Number(v) >= 1 && Number(v) <= 50 ? null : "Enter your CQ zone (or, in Japan, your prefecture number, 1 to 50).";
    case "cq160":
      return /^[A-Z]{2}$/.test(v) || (/^\d{1,2}$/.test(v) && Number(v) >= 1 && Number(v) <= 40)
        ? null
        : "Enter your state or province (like CT) if you're in the 48 states or Canada, otherwise your CQ zone (1 to 40).";
    case "iaru":
      return (/^\d{1,2}$/.test(v) && Number(v) >= 1 && Number(v) <= 90) || /^[A-Z][A-Z0-9]{1,5}$/.test(v)
        ? null
        : "Enter your ITU zone (1 to 90), or your society's abbreviation if you're a headquarters station.";
    case "arrl10":
      // DX stations send a serial number, which is added for them, so there is nothing to enter.
      return v === "" || /^[A-Z]{2,4}$/.test(v) ? null : "Enter your state or province (like CT) if you're in W, VE or Mexico, otherwise leave it empty.";
    case "iota":
      // A world station has no reference to send, so empty is right for it.
      return v === "" || /^(AF|AN|AS|EU|NA|OC|SA)-?\d{3}$/.test(v) ? null : "Enter your IOTA reference, like OC-001, or leave it empty if you are not on an island.";
    case "yudx":
      // Stations outside Serbia send a serial number, which is added for them: nothing to enter. A YU or YT
      // station sends its county, and is told on each contact if it hasn't set one.
      return v === "" || /^[A-Z]{2,3}$/.test(v) ? null : "Enter your county (like SBB) if you are a YU or YT station, otherwise leave it empty.";
    case "pota": {
      // POTA parks (several, for an n-fer) and a WWFF reference (one at a time), with commas between. As parkRefs reads
      // them: ZLOTA's and WWBOTA's have a slash of their own (ZLH/BP-029, B/G-2055).
      const parks = parkRefs(v);
      if (!parks.length || !parks.every((p) => PARK_REF.test(p)))
        return "Enter the park you're activating: a POTA park like AU-1961, a WWFF reference like VKFF-0195, an AUSParks park like AUS-0133, a ZLOTA place like ZLP/WC-0145, or more than one, with commas between.";
      if (parks.filter(isWwff).length > 1) return "WWFF activates one reference at a time: keep one VKFF (or other WWFF) reference.";
      return null;
    }
    case "sota":
      return summitRef(v) ? null : "Enter the summit you're activating, like W4C/CM-001.";
    case "cq_ww_rtty":
      // The zone, and in the 48 states or Canada the state or province after it.
      return /^\d{1,2}( [A-Z]{2,3})?$/.test(v) && Number(v.split(" ")[0]) >= 1 && Number(v.split(" ")[0]) <= 40
        ? null
        : "Enter your CQ zone (1 to 40), and your state or province after it if you're in the 48 states or Canada, like 05 MA.";
    case "home":
      // 9A DX: stations outside Croatia send their ITU zone, so it's entered here like a home station's code.
      if (contest.home?.others_send_itu_zone) {
        const zone = /^\d{1,2}$/.test(v) && Number(v) >= 1 && Number(v) <= 90;
        return zone || contest.home.codes.includes(v)
          ? null
          : `Enter your ITU zone (1 to 90), or in the contest's home country your ${contest.home.label.toLowerCase()} (like ${contest.home.codes.includes("ZG") ? "ZG" : contest.home.codes[0]}).`;
      }
      // Stations outside the home countries send a serial number (or nothing), which is added for them: nothing to enter.
      return v === "" || /^[A-Z0-9]{1,4}$/.test(v) ? null : `Enter your ${label} if you're in the contest's home country, otherwise leave it empty.`;
    case "field_day":
      return /^\d{1,2}[A-G] [A-Z]{2,3}$/.test(v) ? null : "Enter your class and section, like 3A CT.";
    case "alara":
      return /^[A-Z-]+ (ALARA|YL|OM)$/.test(v) ? null : "Enter your name, then ALARA if you're a member, otherwise YL or OM, like JENNY YL.";
    case "naqp":
      return /^[A-Z-]+( [A-Z0-9]{1,4})?$/.test(v)
        ? null
        : "Enter your name, and your state, province or prefix after it if you're in North America, like TREY CA.";
    case "name":
      return /^[A-Z-]+$/.test(v) ? null : "Enter your name, like BOB.";
    case "cwt":
      return /^[A-Z-]+ [A-Z0-9]+$/.test(v) ? null : "Enter your name and CWops member number, like BOB 1234.";
    case "age":
      return /^\d{1,2}$/.test(v) ? null : "Enter your age, two digits (00 for a YL).";
    case "sweepstakes":
      return /^[QABUMS] \d{2} [A-Z]{2,3}$/.test(v)
        ? null
        : "Enter your precedence, check and section, like A 72 CT.";
    default:
      return (contest.number_list ? /^[A-Za-z0-9]+$/ : /^\d+$/).test(v) ? null : `Enter your ${label} to send.`;
  }
}
