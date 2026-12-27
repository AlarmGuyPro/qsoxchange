/** Band edges and where CW, digital and phone sit (kHz), roughly the IARU plans. */
export type Plan = { lo: number; hi: number; cw: number; dig: number; step: number };

export const PLANS: Record<string, Plan> = {
  "160m": { lo: 1800, hi: 2000, cw: 1838, dig: 1843, step: 25 },
  "80m": { lo: 3500, hi: 3800, cw: 3570, dig: 3600, step: 50 },
  "60m": { lo: 5351.5, hi: 5366.5, cw: 5354, dig: 5357, step: 5 },
  "40m": { lo: 7000, hi: 7300, cw: 7040, dig: 7080, step: 50 },
  "30m": { lo: 10100, hi: 10150, cw: 10130, dig: 10150, step: 10 },
  "20m": { lo: 14000, hi: 14350, cw: 14070, dig: 14100, step: 50 },
  "17m": { lo: 18068, hi: 18168, cw: 18095, dig: 18110, step: 20 },
  "15m": { lo: 21000, hi: 21450, cw: 21070, dig: 21150, step: 50 },
  "12m": { lo: 24890, hi: 24990, cw: 24915, dig: 24930, step: 20 },
  "10m": { lo: 28000, hi: 29700, cw: 28070, dig: 28300, step: 200 },
  "6m": { lo: 50000, hi: 54000, cw: 50100, dig: 50320, step: 500 },
  "2m": { lo: 144000, hi: 148000, cw: 144100, dig: 144150, step: 500 },
};

export type Segment = "CW" | "DIG" | "PH";

/** Which part of its band plan a frequency is in. */
export function segmentAt(band: string, khz: number): Segment | null {
  const p = PLANS[band];
  if (!p || khz < p.lo || khz > p.hi) return null;
  return khz < p.cw ? "CW" : khz < p.dig ? "DIG" : "PH";
}

/** FT8 and FT4 dial frequencies (kHz); signals sit up to 3 kHz above. */
const FT8 = [1840, 3573, 5357, 7074, 10136, 14074, 18100, 21074, 24915, 28074, 50313, 144174];
const FT4 = [3575.5, 7047.5, 10140, 14080, 18104, 21140, 24919, 28180, 50318, 144170];
/** Where to start on a band in a mode, with nothing logged there yet (kHz): FT8's and FT4's dials, CW just inside its
 * end of the band, phone where it's usually heard (SSB; FM at 146.500 on 2 m and 29.600 on 10 m). Null for a band
 * that isn't planned here. */
export function startKhz(band: string, mode: string): number | null {
  const p = PLANS[band];
  if (!p) return null;
  const m = mode.toUpperCase();
  const dialBands = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m", "2m"];
  const ft4Bands = ["80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m", "2m"];
  if (m === "FT8") return FT8[dialBands.indexOf(band)] ?? null;
  if (m === "FT4") return ft4Bands.includes(band) ? FT4[ft4Bands.indexOf(band)] : null;
  // 30 kHz in, or less where the CW part is narrower (17 m's ends at 18.095): never past its top 15 kHz.
  if (m === "CW") return band === "60m" ? 5354 : p.lo + Math.min(30, p.cw - p.lo - 15);
  if (m === "FM") return band === "2m" ? 146500 : band === "10m" ? 29600 : band === "6m" ? 52525 : null;
  // No phone on 30 m.
  const ssb: Record<string, number> = {
    "160m": 1850, "80m": 3620, "60m": 5363, "40m": 7150, "20m": 14250, "17m": 18140,
    "15m": 21250, "12m": 24950, "10m": 28450, "6m": 50150, "2m": 144200,
  };
  // Data modes other than FT8 and FT4 (RTTY, PSK) sit at the band's digital spot.
  return ["SSB", "AM", "DIGITALVOICE"].includes(m) ? (ssb[band] ?? null) : band === "30m" ? 10140 : p.dig;
}

const near = (dials: number[], khz: number) => dials.some((d) => khz >= d - 0.2 && khz <= d + 3.2);

/** Modes a spot's comment may name, as the general log's modes. */
const NAMED: Record<string, string> = {
  FT8: "FT8",
  FT4: "FT4",
  CW: "CW",
  RTTY: "RTTY",
  SSB: "SSB",
  USB: "SSB",
  LSB: "SSB",
  AM: "AM",
  FM: "FM",
  PSK: "PSK31",
  PSK31: "PSK31",
  BPSK31: "PSK31",
  JS8: "JS8",
  Q65: "Q65",
  JT65: "JT65",
  JT9: "JT9",
  MSK144: "MSK144",
  OLIVIA: "OLIVIA",
  SSTV: "SSTV",
};

/** The first mode a spot's comment names, e.g. "FT8 -12dB" or "UP 2 LSB". */
export function namedMode(comment: string): string | null {
  return (
    comment
      .toUpperCase()
      .split(/[^A-Z0-9]+/)
      .map((w) => NAMED[w])
      .find(Boolean) ?? null
  );
}

/**
 * The mode a spot is most likely in: one its comment names (e.g. "FT8 -12dB"),
 * else FT8 or FT4 on their calling frequencies, else what the band plan has there.
 */
export function spotMode(band: string, khz: number, comment: string): string | null {
  const named = namedMode(comment);
  if (named) return named;
  // FT8 first: on 80m the two windows overlap, and FT8 is far busier.
  if (near(FT8, khz)) return "FT8";
  if (near(FT4, khz)) return "FT4";
  switch (segmentAt(band, khz)) {
    case "CW":
      return "CW";
    case "DIG":
      return "FT8";
    case "PH":
      return "SSB";
    default:
      return null;
  }
}
