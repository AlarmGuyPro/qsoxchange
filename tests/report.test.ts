// A GitHub issue made in the app: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { PASTE_HERE, reportBody, reportUrl, type Report } from "../src/lib/report.ts";

const base: Report = {
  kind: "bug",
  title: "Keyer silent",
  what: "No audio from F1",
  expected: "CQ sent",
  steps: "",
  context: [["Version", "26.12.44"], ["System", "windows x86_64"]],
  diagnostics: true,
};

test("a problem has the form's sections, the context and where to paste the report", () => {
  const body = reportBody(base);
  assert.match(body, /### What happened\n\nNo audio from F1/);
  assert.match(body, /### How to make it happen\n\n_No response_/);
  assert.match(body, /- Version: 26\.12\.44/);
  assert.ok(body.includes(PASTE_HERE));
});

test("an idea has its own sections, and no report unless asked", () => {
  const body = reportBody({ ...base, kind: "idea", what: "A gray line clock", diagnostics: false });
  assert.match(body, /### The idea\n\nA gray line clock/);
  assert.ok(!body.includes("What happened") && !body.includes(PASTE_HERE));
  assert.ok(reportUrl({ ...base, kind: "idea" }).includes("labels=enhancement"));
});

test("a long description is cut, keeping the context", () => {
  const body = reportBody({ ...base, what: "x".repeat(9000) });
  assert.ok(body.length <= 4000);
  assert.ok(body.includes("cut short") && body.includes("- Version: 26.12.44") && body.includes(PASTE_HERE));
});

test("the link goes to the repository's new issue, title and body filled in", () => {
  const url = new URL(reportUrl(base));
  assert.equal(url.pathname, "/ezypezy22/qsoxchange/issues/new");
  assert.equal(url.searchParams.get("title"), "Keyer silent");
  assert.equal(url.searchParams.get("labels"), "bug");
});
