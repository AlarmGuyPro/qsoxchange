// A window's content as a page of its own (the contest report saved to keep, attach or put on a club's site): what's
// shown, with the app's styles copied in, so its charts and tables look as they do here in any browser, offline.

/** Every style rule the window has (the app's own, and each component's), as text. */
function styles(): string {
  const out: string[] = [];
  for (const sheet of Array.from(document.styleSheets)) {
    try {
      for (const rule of Array.from(sheet.cssRules)) out.push(rule.cssText);
    } catch {
      // A sheet from elsewhere (a web font's) can't be read: the page does without it.
    }
  }
  return out.join("\n");
}

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** A standalone HTML page of `content` (an element shown now), titled `title`, with a line under the title. */
export function standalonePage(title: string, subtitle: string, content: Element): string {
  const root = document.documentElement;
  const theme = root.getAttribute("data-theme");
  return `<!doctype html>
<html lang="en"${theme ? ` data-theme="${escape(theme)}"` : ""} style="${escape(root.getAttribute("style") ?? "")}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<style>
${styles()}
body { margin: 0 auto; padding: 24px 16px; max-width: 900px; height: auto; overflow: auto; }
.page-head h1 { margin: 0 0 4px; font-size: 1.4rem; }
.page-head p { margin: 0 0 16px; color: var(--muted); font-size: 0.9rem; }
</style>
</head>
<body>
<header class="page-head"><h1>${escape(title)}</h1><p>${escape(subtitle)}</p></header>
<main>
${content.innerHTML}
</main>
</body>
</html>
`;
}
