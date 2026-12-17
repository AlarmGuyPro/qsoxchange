import { test } from "node:test";
import assert from "node:assert/strict";
import { chaseDone, chaseMatches, parseBands, type ChaseItem } from "../src/lib/chase.ts";
import { workedIndex } from "../src/lib/needed.ts";

const call: ChaseItem = { kind: "call", call: "3Y0J", name: "3Y0J", bands: [], added: "" };
const country: ChaseItem = { kind: "dxcc", dxcc: 24, name: "Bouvet", bands: ["20m", "40m"], added: "" };

test("chase: matching a spot", () => {
  assert.ok(chaseMatches(call, "3Y0J", 24, "20m"));
  assert.ok(chaseMatches(call, "3Y0J/P", 24, "20m"));
  assert.ok(!chaseMatches(call, "3Y0K", 24, "20m"));
  assert.ok(chaseMatches(country, "3Y0X", 24, "40m"));
  assert.ok(!chaseMatches(country, "3Y0X", 24, "15m"));
  assert.ok(!chaseMatches(country, "JA1AA", 339, "20m"));
});

test("chase: done when worked on every band wanted", () => {
  const ix = workedIndex([[24, "20m", "CW", false]], []);
  assert.ok(!chaseDone(country, ix, new Map()));
  assert.ok(chaseDone(country, workedIndex([[24, "20m", "CW", false], [24, "40m", "PH", false]], []), new Map()));
  assert.ok(!chaseDone(call, ix, new Map()));
  assert.ok(chaseDone(call, ix, new Map([["3Y0J", ["15m"]]])));
  assert.deepEqual(parseBands("20, 40 6m 70cm 20"), ["20m", "40m", "6m", "70cm"]);
});
