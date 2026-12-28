// ZLOTA's places and WWBOTA's bunkers as references: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bunkerRef, isWwbota, isZlota, parkProgram, parkRefs, PARK_REF, summitRef, zlotaNeeded, zlotaRef } from "../src/lib/exchange.ts";

test("ZLOTA references of every kind", () => {
  assert.equal(zlotaRef("zlp/wc0145"), "ZLP/WC-0145");
  assert.equal(zlotaRef("ZLV/ROT-002"), "ZLV/ROT-002");
  assert.equal(zlotaRef("zll/0228"), "ZLL/0228");
  assert.equal(zlotaRef("ZL1/WK-034"), null, "a SOTA summit");
  assert.equal(parkProgram("ZLH/BP-029"), "ZLOTA");
  assert.ok(isZlota("ZLI/OT-038") && PARK_REF.test("ZLI/OT-038") && PARK_REF.test("ZLL/0228"));
  assert.deepEqual([zlotaNeeded("ZLH/BP-029"), zlotaNeeded("ZLI/OT-038"), zlotaNeeded("ZLL/0228"), zlotaNeeded("ZLP/WC-0145")], [1, 1, 2, 4]);
  // A hut is written as a summit is, but isn't one.
  assert.equal(summitRef("ZLH/WK-008"), null);
  assert.equal(summitRef("ZL1/WK-034"), "ZL1/WK-034");
});

test("WWBOTA bunkers", () => {
  assert.equal(bunkerRef("b/g2055"), "B/G-2055");
  assert.equal(bunkerRef("B/9A-0001"), "B/9A-0001");
  assert.ok(isWwbota("B/G-2055") && PARK_REF.test("B/G-2055"));
  assert.equal(parkProgram("B/G-2055"), "WWBOTA");
});

test("references with a slash of their own are kept whole", () => {
  assert.deepEqual(parkRefs("ZLP/WC-0145, NZ-0053"), ["ZLP/WC-0145", "NZ-0053"]);
  assert.deepEqual(parkRefs("B/G-2055 B/G-2634"), ["B/G-2055", "B/G-2634"]);
  assert.deepEqual(parkRefs("US-1234/US-5678"), ["US-1234", "US-5678"]);
  assert.deepEqual(parkRefs("AU-1961, VKFF-0195"), ["AU-1961", "VKFF-0195"]);
});
