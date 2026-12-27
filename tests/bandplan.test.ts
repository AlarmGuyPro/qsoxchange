// Where the field view tunes the radio on a band with nothing logged there yet: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { segmentAt, startKhz } from "../src/lib/bandplan.ts";

test("a band's starting frequency for each mode", () => {
  assert.equal(startKhz("20m", "FT8"), 14074);
  assert.equal(startKhz("40m", "FT8"), 7074);
  assert.equal(startKhz("2m", "FT8"), 144174);
  assert.equal(startKhz("20m", "FT4"), 14080);
  assert.equal(startKhz("160m", "FT4"), null);
  assert.equal(startKhz("20m", "CW"), 14030);
  assert.equal(startKhz("30m", "CW"), 10115);
  assert.equal(startKhz("17m", "CW"), 18080);
  assert.equal(startKhz("20m", "SSB"), 14250);
  assert.equal(startKhz("40m", "SSB"), 7150);
  assert.equal(startKhz("2m", "FM"), 146500);
  assert.equal(startKhz("20m", "FM"), null);
  assert.equal(startKhz("23cm", "SSB"), null);
  assert.equal(startKhz("30m", "SSB"), null, "no phone on 30 m");
});

test("each starting frequency is in its band, and CW's in the CW part", () => {
  for (const band of ["160m", "80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m", "2m"]) {
    for (const mode of ["CW", "SSB", "FT8"]) {
      // No phone on 30 m.
      if (band === "30m" && mode === "SSB") continue;
      const khz = startKhz(band, mode);
      assert.ok(khz != null && segmentAt(band, khz) != null, `${band} ${mode}: ${khz}`);
    }
    assert.equal(segmentAt(band, startKhz(band, "CW")!), "CW", band);
  }
});
