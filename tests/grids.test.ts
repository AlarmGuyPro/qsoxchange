import { test } from "node:test";
import assert from "node:assert/strict";
import { gridStatus, squareAt, squareCorner, squareOf } from "../src/lib/grids.ts";

test("grids: squares, corners and the square a place is in", () => {
  assert.equal(squareOf(" qf56od "), "QF56");
  assert.equal(squareOf("QF5"), "");
  assert.equal(squareOf("ZZ99"), "");
  assert.deepEqual(squareCorner("QF56"), [150, -34]);
  assert.deepEqual(squareCorner("FN42"), [-72, 42]);
  assert.equal(squareAt(151.2, -33.9), "QF56");
  assert.equal(squareAt(-71.1, 42.4), "FN42");
});

test("grids: confirmed beats worked, and a band can be picked", () => {
  const rows: [string, string, boolean][] = [["QF56", "20m", false], ["QF56", "40m", true], ["FN42", "20m", false]];
  assert.deepEqual([...gridStatus(rows, null)], [["QF56", 2], ["FN42", 1]]);
  assert.deepEqual([...gridStatus(rows, "20m")], [["QF56", 1], ["FN42", 1]]);
});
