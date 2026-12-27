// The field view's countdown to a counted activation: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { countdown, type CountedContact } from "../src/lib/countdown.ts";

const day = "2026-12-27";
let n = 0;
const q = (call: string, mine: string, over: Partial<CountedContact> = {}): CountedContact => ({
  time: `${day}T01:${String(n++ % 60).padStart(2, "0")}:00Z`,
  call,
  band: "20m",
  sent_exch: mine,
  rcvd_exch: "",
  ...over,
});
const calls = (k: number, mine: string, over: Partial<CountedContact> = {}) => Array.from({ length: k }, (_, i) => q(`VK${i}AAA`, mine, over));

test("POTA: ten in the UTC day, dupes and other days left out", () => {
  const log = [...calls(7, "AU-1961"), q("VK9ZZZ", "AU-1961", { dupe: true }), q("VK8ZZZ", "AU-1961", { time: "2026-12-26T23:00:00Z" })];
  assert.deepEqual(countdown("pota", ["AU-1961"], log, day)?.left, 3);
  const done = countdown("pota", ["AU-1961"], calls(10, "AU-1961"), day)!;
  assert.ok(done.done && done.left === 0);
});

test("a two-fer counts down to the reference with the most to go", () => {
  // VKFF needs ten over the log, and the POTA park ten today: yesterday's six count for VKFF alone.
  const yesterday = calls(6, "AU-1961, VKFF-0195", { time: "2026-12-26T05:00:00Z" });
  const c = countdown("pota", ["AU-1961", "VKFF-0195"], [...yesterday, ...calls(5, "AU-1961, VKFF-0195")], day)!;
  assert.deepEqual(c.each, [
    { ref: "AU-1961", have: 5, need: 10 },
    { ref: "VKFF-0195", have: 11, need: 10 },
  ]);
  assert.equal(c.left, 5);
  // WWFF elsewhere needs 44.
  assert.equal(countdown("pota", ["ONFF-0001"], calls(4, "ONFF-0001"), day)?.left, 40);
});

test("SiOTA: three, one of them on HF, over every visit", () => {
  const vhf = calls(3, "VK-YND2", { band: "2m" });
  const c = countdown("pota", ["VK-YND2"], vhf, day)!;
  assert.ok(c.left === 0 && c.hf && !c.done, "three, but none on HF");
  assert.ok(countdown("pota", ["VK-YND2"], [...vhf, q("ZL1AAA", "VK-YND2")], day)!.done);
  // Earlier visits (in other logs) count toward the three: the total across every log, this one's among them.
  assert.equal(countdown("pota", ["VK-YND2"], calls(1, "VK-YND2"), day, { "VK-YND2": 3 })!.left, 0);
  assert.equal(countdown("pota", ["VK-YND2"], calls(1, "VK-YND2"), day, { "VK-YND2": 2 })!.left, 1);
});

test("AUSParks: ten over every visit", () => {
  assert.equal(countdown("pota", ["AUS-2733"], calls(2, "AUS-2733"), day, { "AUS-2733": 7 })!.left, 3);
});

test("SOTA: four different stations in the day", () => {
  const log = [q("VK2AAA", "VK2/HU-001"), q("VK2AAA/P", "VK2/HU-001", { band: "40m" }), q("VK3BBB", "VK2/HU-001")];
  assert.equal(countdown("sota", ["VK2/HU-001"], log, day)!.left, 2, "the same station twice is one");
  assert.ok(countdown("sota", ["VK2/HU-001"], [...log, q("VK4CCC", "VK2/HU-001"), q("VK5DDD", "VK2/HU-001")], day)!.done);
});

test("no references, no countdown", () => {
  assert.equal(countdown("pota", [], [], day), null);
  assert.equal(countdown("sota", [], [], day), null);
});
