import { test } from "node:test";
import assert from "node:assert/strict";
import { radioName } from "../src/lib/radioname.ts";
import type { RigConfig } from "../src/lib/api.ts";

const rig = (r: Partial<RigConfig>) => radioName(r as RigConfig);

test("a radio goes by its model, or by what it's reached through", () => {
  assert.equal(rig({ kind: "ic705", ble_name: "" }), "IC-705");
  assert.equal(rig({ kind: "ic705", ble_name: "ICOM BT(IC-705)" }), "ICOM BT(IC-705)");
  assert.equal(rig({ kind: "icom_usb", icom_model: "IC-7100" }), "IC-7100");
  assert.equal(rig({ kind: "yaesu_usb", yaesu_model: "FTDX10" }), "FTDX10");
  assert.equal(rig({ kind: "flex" }), "FlexRadio");
  assert.equal(rig({ kind: "rigctld" }), "Radio");
});
