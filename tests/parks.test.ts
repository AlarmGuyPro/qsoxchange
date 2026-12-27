// Park references as the log setup and the activation panel read them: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { isSiota, isWwff, PARK_REF, parkProgram, parkRefs } from "../src/lib/exchange.ts";

test("park references are tidied as they're logged, so each is counted once", () => {
  assert.deepEqual(parkRefs("VKFF2293"), ["VKFF-2293"]);
  assert.deepEqual(parkRefs("vk0123, vkff-2293"), ["VK-0123", "VKFF-2293"]);
  assert.deepEqual(parkRefs("VK 0123"), ["VK-0123"]);
  assert.deepEqual(parkRefs("9a0001"), ["9A-0001"]);
  assert.deepEqual(parkRefs("K-10050"), ["K-10050"]);
  // Not a reference: kept as typed, for the setup's check to say so.
  assert.deepEqual(parkRefs("nowhere"), ["NOWHERE"]);
});

test("WWFF references are told from POTA parks", () => {
  assert.ok(isWwff("VKFF-2293") && isWwff("KFF-1234"));
  assert.ok(!isWwff("VK-0123") && !isWwff("US-1234"));
});

test("SiOTA silos are taken beside parks, and told apart from them", () => {
  assert.deepEqual(parkRefs("AU-1961, vkynd2"), ["AU-1961", "VK-YND2"]);
  assert.deepEqual(parkRefs("VK-PNO5"), ["VK-PNO5"]);
  assert.ok(isSiota("VK-YND2") && !isSiota("VK-0123") && !isSiota("VKFF-0195"));
  assert.equal(parkProgram("VK-YND2"), "SIOTA");
  assert.equal(parkProgram("VK-0123"), "POTA");
  assert.ok(PARK_REF.test("VK-YND2") && PARK_REF.test("AU-1961") && !PARK_REF.test("VK-YND"));
});
