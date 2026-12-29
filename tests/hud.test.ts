// The mini and operator HUDs: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mini, operators } from "../src/lib/hud.ts";

const at = (min: number) => new Date(Date.UTC(2026, 11, 1, 0, 0) + min * 60_000).toISOString();
const now = Date.UTC(2026, 11, 1, 2, 0);

test("the mini HUD counts the last hour and ten minutes, not dupes", () => {
  const rows = [
    { time: at(30), operator: "" },
    { time: at(65), operator: "" },
    { time: at(112), operator: "" },
    { time: at(115), operator: "", dupe: true },
  ];
  const m = mini(rows, now);
  assert.equal(m.last60, 2);
  assert.equal(m.last10, 6);
  assert.equal(m.sinceLast, 8);
});

test("each operator's contacts, time on and share, and who's on now", () => {
  const rows = [
    { time: at(0), operator: "VK2YI" },
    { time: at(10), operator: "VK2YI" },
    { time: at(20), operator: "VK2YI" },
    { time: at(100), operator: "vk5ir" },
    { time: at(110), operator: "VK5IR" },
    { time: at(111), operator: "" }, // the station's own call
  ];
  const { list, current } = operators(rows, "VK2ABC", now);
  assert.equal(current, "VK2ABC");
  const yi = list.find((o) => o.op === "VK2YI")!;
  const ir = list.find((o) => o.op === "VK5IR")!;
  assert.equal(list[0].op, "VK2YI");
  assert.equal(yi.on, 20 * 60_000);
  assert.equal(ir.on, 10 * 60_000);
  assert.ok(Math.abs(yi.share - 2 / 3) < 1e-9);
  assert.equal(ir.last60, 2);
  assert.equal(yi.rate, 9);
});
