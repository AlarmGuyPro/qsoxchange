// A skipped update isn't offered again by the quiet checks, and the next one is: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { offered, skippedVersion, skipVersion, stillShown, type SkipStore, isNewer } from "../src/lib/updateskip.ts";

function memory(): SkipStore {
  const m = new Map<string, string>();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v) };
}

test("a skipped version isn't offered again, the next one is", () => {
  const s = memory();
  assert.equal(skippedVersion(s), "");
  assert.equal(offered("26.12.42", skippedVersion(s)), true);
  skipVersion("26.12.42", s);
  assert.equal(offered("26.12.42", skippedVersion(s)), false);
  assert.equal(offered("26.12.43", skippedVersion(s)), true);
});

test("with nowhere to keep it, nothing is skipped", () => {
  assert.equal(skippedVersion(null), "");
  skipVersion("26.12.42", null);
  const broken: SkipStore = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  assert.equal(skippedVersion(broken), "");
  skipVersion("26.12.42", broken);
  assert.equal(offered("", ""), false, "no version, nothing to offer");
});

test("a skipped version About has shown stays shown through the quiet checks", () => {
  // About found 26.12.43, skipped before: the next quiet check leaves its Update button.
  assert.equal(stillShown(true, "26.12.43", "26.12.43", "26.12.43"), true);
  // Not shown: the quiet check passes it over, as ever.
  assert.equal(stillShown(true, "26.12.43", "26.12.43", undefined), false);
  // A newer one than the skipped: offered as usual, not kept back.
  assert.equal(stillShown(true, "26.12.44", "26.12.43", "26.12.43"), false);
  // About's own check sets what it found.
  assert.equal(stillShown(false, "26.12.43", "26.12.43", "26.12.43"), false);
});

test("a newer version is newer part by part, as numbers", () => {
  assert.ok(isNewer("26.12.46", "26.12.45"));
  assert.ok(isNewer("27.1.1", "26.12.45"));
  assert.ok(isNewer("26.12.100", "26.12.45"));
  assert.ok(!isNewer("26.12.45", "26.12.45"));
  assert.ok(!isNewer("26.12.9", "26.12.45"));
  assert.ok(isNewer("v26.12.46", "26.12.45"));
});
