// The field view's call-box commands: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { callThenSpace, describeFieldCommands, looksLikeCall, multipleCalls, parseFieldCommand, type FieldContext } from "../src/lib/fieldcmd.ts";

const ctx: FieldContext = {
  bands: ["160m", "80m", "40m", "20m", "15m", "10m", "6m", "2m", "70cm"],
  modes: ["SSB", "CW", "FT8", "FT4", "AM", "FM"],
  freqKhz: 14285,
  now: new Date("2026-12-26T08:30:00Z"),
};
const parse = (t: string, c: Partial<FieldContext> = {}) => parseFieldCommand(t, { ...ctx, ...c });

test("a call is never a command", () => {
  for (const call of ["VK2ABC", "vk3abc/p", "ZL1XYZ", "4M5A", "2E0ABC", "K1A", "VK2YI/QRP"]) assert.equal(parse(call), null, call);
});

test("bands and modes, in any case, only the log's", () => {
  assert.deepEqual(parse("20m"), [{ kind: "band", band: "20m" }]);
  assert.deepEqual(parse("70CM"), [{ kind: "band", band: "70cm" }]);
  assert.deepEqual(parse("cw"), [{ kind: "mode", mode: "CW" }]);
  assert.deepEqual(parse("ft8"), [{ kind: "mode", mode: "FT8" }]);
  // Not a band this log takes.
  assert.equal(parse("12m"), null);
  assert.equal(parse("RTTY"), null);
});

test("frequencies in kHz or MHz pick their band; numbers out of every band aren't frequencies", () => {
  assert.deepEqual(parse("14.074"), [{ kind: "freq", khz: 14074, band: "20m" }]);
  assert.deepEqual(parse("7144"), [{ kind: "freq", khz: 7144, band: "40m" }]);
  assert.deepEqual(parse("14285.5"), [{ kind: "freq", khz: 14285.5, band: "20m" }]);
  assert.deepEqual(parse("146.5"), [{ kind: "freq", khz: 146500, band: "2m" }]);
  assert.equal(parse("599"), null);
  assert.equal(parse("59"), null);
  // A band the log doesn't take (30m).
  assert.equal(parse("10.136"), null);
});

test(".247 changes only what's after the MHz", () => {
  assert.deepEqual(parse(".247"), [{ kind: "freq", khz: 14247, band: "20m" }]);
  assert.deepEqual(parse(".0745", { freqKhz: 7144 }), [{ kind: "freq", khz: 7074.5, band: "40m" }]);
  assert.equal(parse(".247", { freqKhz: null }), null);
});

test("times: today in UTC, yesterday if still to come, or that long ago", () => {
  assert.deepEqual(parse("0815Z"), [{ kind: "time", time: "2026-12-26T08:15:00.000Z" }]);
  assert.deepEqual(parse("@0815"), [{ kind: "time", time: "2026-12-26T08:15:00.000Z" }]);
  assert.deepEqual(parse("08:15"), [{ kind: "time", time: "2026-12-26T08:15:00.000Z" }]);
  // 23:50 hasn't come yet today: it was last night.
  assert.deepEqual(parse("2350z"), [{ kind: "time", time: "2026-12-25T23:50:00.000Z" }]);
  assert.deepEqual(parse("-5m"), [{ kind: "time", time: "2026-12-26T08:25:00.000Z" }]);
  assert.deepEqual(parse("-90"), [{ kind: "time", time: "2026-12-26T07:00:00.000Z" }]);
  assert.deepEqual(parse("-2h"), [{ kind: "time", time: "2026-12-26T06:30:00.000Z" }]);
  assert.deepEqual(parse("now"), [{ kind: "now" }]);
  assert.equal(parse("2575Z"), null);
  // A bare 0815 is neither a time nor a frequency.
  assert.equal(parse("0815"), null);
});

test("several in one line, or none if any word isn't one", () => {
  assert.deepEqual(parse("14.074 ft8"), [
    { kind: "freq", khz: 14074, band: "20m" },
    { kind: "mode", mode: "FT8" },
  ]);
  assert.deepEqual(parse("40m CW -10m").map((c) => c.kind), ["band", "mode", "time"]);
  assert.equal(parse("20m VK2ABC"), null);
});

test("spotting, undo and help", () => {
  assert.deepEqual(parse("spot"), [{ kind: "spot", comment: "" }]);
  assert.deepEqual(parse("SPOTME QRP 5W into a dipole"), [{ kind: "spot", comment: "QRP 5W into a dipole" }]);
  assert.deepEqual(parse("spme"), [{ kind: "spot", comment: "" }]);
  assert.deepEqual(parse("QRT"), [{ kind: "spot", comment: "QRT" }]);
  assert.deepEqual(parse("undo"), [{ kind: "undo" }]);
  assert.deepEqual(parse("share"), [{ kind: "share" }]);
  assert.deepEqual(parse("light"), [{ kind: "theme", mode: "light" }]);
  assert.deepEqual(parse("DARK"), [{ kind: "theme", mode: "dark" }]);
  assert.deepEqual(parse("bigger"), [{ kind: "size", step: 1 }]);
  assert.deepEqual(parse("SMALLER"), [{ kind: "size", step: -1 }]);
  assert.deepEqual(parse("?"), [{ kind: "help" }]);
  assert.deepEqual(parse("help"), [{ kind: "help" }]);
});

test("said before they're applied", () => {
  assert.equal(describeFieldCommands(parse("14.074 FT8")!, ctx.now), "14.074 MHz (20m), FT8");
  assert.equal(describeFieldCommands(parse("2350z")!, ctx.now), "next contact at 23:50Z on 2026-12-25");
  assert.equal(describeFieldCommands(parse("spot QRP")!, ctx.now), "spot yourself: “QRP”");
});

test("a note on the last contact", () => {
  assert.deepEqual(parse("NOTE QSB, big pileup"), [{ kind: "note", text: "QSB, big pileup" }]);
  assert.deepEqual(parse("notes 5W into a dipole"), [{ kind: "note", text: "5W into a dipole" }]);
  // NOTE alone has nothing to add: not a command.
  assert.equal(parse("note"), null);
});

test("several calls at once, with commas", () => {
  assert.deepEqual(multipleCalls("vk3abc,zl1xyz, w4aaa"), ["VK3ABC", "ZL1XYZ", "W4AAA"]);
  assert.deepEqual(multipleCalls("VK2YI/P,2E0ABC,VK/ZL1ABC"), ["VK2YI/P", "2E0ABC", "VK/ZL1ABC"]);
  assert.deepEqual(multipleCalls("VK3ABC,,ZL1XYZ,"), ["VK3ABC", "ZL1XYZ"]);
  assert.deepEqual(multipleCalls("JA1ABC,3D2AG,4X1AB,9A1A,E73XY"), ["JA1ABC", "3D2AG", "4X1AB", "9A1A", "E73XY"]);
  // One call, or something that isn't calls: not this.
  assert.equal(multipleCalls("VK3ABC"), null);
  assert.equal(multipleCalls("VK3ABC,20m"), null);
  assert.equal(multipleCalls("NOTE a,b"), null);
});

test("the power, in watts, from the next contact", () => {
  assert.deepEqual(parse("5W"), [{ kind: "power", watts: 5 }]);
  assert.deepEqual(parse("100w"), [{ kind: "power", watts: 100 }]);
  assert.deepEqual(parse("0.5W"), [{ kind: "power", watts: 0.5 }]);
  assert.deepEqual(parse("20m 10W"), [{ kind: "band", band: "20m" }, { kind: "power", watts: 10 }]);
  assert.equal(parse("0W"), null);
  assert.equal(parse("50000W"), null);
  // A call with a W in it isn't power.
  assert.equal(parse("5W1ABC"), null);
});

test("another operator, and back to you", () => {
  assert.deepEqual(parse("OP/VK2ABC"), [{ kind: "operator", call: "VK2ABC" }]);
  assert.deepEqual(parse("op.vk2abc"), [{ kind: "operator", call: "VK2ABC" }]);
  assert.deepEqual(parse("OPER/ZL1XYZ"), [{ kind: "operator", call: "ZL1XYZ" }]);
  assert.deepEqual(parse("OP"), [{ kind: "operator", call: "" }]);
  assert.equal(parse("OP/X"), null);
});

test("QRV, QSY and QRX spot you, with a comment", () => {
  assert.deepEqual(parse("QRV"), [{ kind: "spot", comment: "QRV" }]);
  assert.deepEqual(parse("QSY up 5"), [{ kind: "spot", comment: "QSY up 5" }]);
  assert.deepEqual(parse("QRX 10"), [{ kind: "spot", comment: "QRX 10 min" }]);
  assert.deepEqual(parse("QRX 10 lunch"), [{ kind: "spot", comment: "QRX 10 min, lunch" }]);
  assert.deepEqual(parse("QRX"), [{ kind: "spot", comment: "QRX" }]);
});

test("a reminder, and the weather", () => {
  assert.deepEqual(parse("TODO photo of the sign"), [{ kind: "todo", text: "photo of the sign" }]);
  assert.equal(parse("TODO"), null);
  assert.deepEqual(parse("weather"), [{ kind: "weather" }]);
});

test("bands above 1 GHz by their frequency, when the log takes them", () => {
  const c = { bands: [...ctx.bands, "23cm", "13cm", "3cm"] };
  assert.deepEqual(parse("1.2G", c), [{ kind: "band", band: "23cm" }]);
  assert.deepEqual(parse("2.4ghz", c), [{ kind: "band", band: "13cm" }]);
  assert.deepEqual(parse("10G", c), [{ kind: "band", band: "3cm" }]);
  assert.equal(parse("10G"), null, "not a band this log takes");
  assert.equal(parse("5.7G", c), null);
  // Or by their frequency, as Cabrillo names them.
  assert.deepEqual(parse("1.2g", { bands: ["2m", "70cm", "1.2G", "10G"] }), [{ kind: "band", band: "1.2G" }]);
  assert.deepEqual(parse("10GHz", { bands: ["2m", "70cm", "1.2G", "10G"] }), [{ kind: "band", band: "10G" }]);
});

test("a call's shape: real ones pass, gibberish run on after a call doesn't", () => {
  for (const c of ["VK5IR", "vk2abc/p", "ZL1ABC", "2E0ABC", "3D2AG/P", "VK9/VK2ABC", "K/VK2ABC/QRP", "VK100WIA", "4U1ITU", "J28XX", "E7AB", "W1AW/MM"]) {
    assert.ok(looksLikeCall(c), c);
  }
  for (const c of ["VK5IRJIBBERISH", "VK5IR JUNK", "20M", "HELLO", "12345", "VK", "ABC1"]) {
    assert.ok(!looksLikeCall(c), c);
  }
});

test("a space after a call goes on to the reports; a space in a command doesn't", () => {
  assert.equal(callThenSpace("W1AW ", ctx), "W1AW");
  assert.equal(callThenSpace("VK2ABC/P ", ctx), "VK2ABC/P");
  for (const t of ["W1AW", "SPOT ", "SPOT QRP ", "14.074 ", "20M ", "5W ", "OP/VK2ABC ", "NOTE W1AW ", "VK3ABC, ", "QRX ", ""]) {
    assert.equal(callThenSpace(t, ctx), null, t);
  }
});
