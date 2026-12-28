// A new GitHub issue from inside QSOXchange: what the user wrote, in the sections the issue forms use (so the triage
// workflow reads them the same way), with a few lines about this QSOXchange, opened as a pre-filled link. The whole
// diagnostics report is too big for a link: it goes to the clipboard, to paste in where the body says.

export const REPO = "https://github.com/ezypezy22/qsoxchange";

export type Report = {
  kind: "bug" | "idea";
  title: string;
  /** A problem: what happened. An idea: the idea. */
  what: string;
  /** A problem: what you expected. */
  expected?: string;
  /** A problem: how to make it happen. An idea: how you do it now. */
  steps?: string;
  /** Version, system, radio, open log. */
  context: [string, string][];
  /** The diagnostics report is on the clipboard, to paste in. */
  diagnostics: boolean;
};

/** Where the diagnostics report is to be pasted: the user replaces this line. */
export const PASTE_HERE = "(The diagnostics report is on your clipboard: paste it here, in place of this line.)";

/** A link can be about 8,000 characters: the body is kept well inside that once encoded. */
const MAX_BODY = 4000;

export function reportBody(r: Report): string {
  const section = (heading: string, text: string | undefined, none = "_No response_") => [`### ${heading}`, "", text?.trim() || none, ""];
  const lines =
    r.kind === "bug"
      ? [...section("What happened", r.what), ...section("What you expected", r.expected), ...section("How to make it happen", r.steps)]
      : [...section("The idea", r.what), ...section("How you do it now", r.steps)];
  lines.push("### This QSOXchange", "", ...r.context.map(([k, v]) => `- ${k}: ${v}`), "");
  if (r.diagnostics) lines.push("### Diagnostic report", "", "<details><summary>Diagnostics</summary>", "", "```text", PASTE_HERE, "```", "", "</details>", "");
  let body = lines.join("\n").trim();
  if (body.length > MAX_BODY) {
    // The user's own words are what's long: cut them, keeping the context and the paste-here after.
    const tail = body.slice(body.indexOf("### This QSOXchange"));
    body = `${body.slice(0, Math.max(0, MAX_BODY - tail.length - 80)).trimEnd()}\n\n…(cut short to fit: add the rest after the issue is open)\n\n${tail}`;
  }
  return body;
}

/** The pre-filled new-issue link. */
export function reportUrl(r: Report): string {
  const params = new URLSearchParams({ title: r.title.trim(), body: reportBody(r), labels: r.kind === "bug" ? "bug" : "enhancement" });
  return `${REPO}/issues/new?${params}`;
}
