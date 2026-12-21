// How much of QSOXchange is on screen: Minimal (the entry line and the log), Standard (the panels most
// operators use), Advanced (everything), or POTA (what an activation needs, chosen by itself for a POTA log).
// Chosen in the title bar and kept on this computer. Each view remembers the panels you hide or show in it
// (see ScorePanel), starting from its own preset.

export type ViewMode = "minimal" | "standard" | "advanced" | "pota";

export const VIEW_MODES: { id: ViewMode; name: string; title: string }[] = [
  { id: "minimal", name: "Minimal", title: "Minimal: the entry line and the log (and the score in a contest)" },
  { id: "standard", name: "Standard", title: "Standard: plus DXCC, By band, the DX cluster and the world map" },
  { id: "advanced", name: "Advanced", title: "Advanced: every panel, and the band spectrum" },
  { id: "pota", name: "POTA", title: "POTA (and WWFF): the entry line, the activation's progress, worked before and the log" },
];

const VIEW_KEY = "qsoxchange.view";
/** The hidden side panels before there were views: what Advanced starts from on a computer that had them. */
const OLD_HIDDEN_KEY = "qsoxchange.tiles.hidden";

function load(): ViewMode {
  try {
    const saved = localStorage.getItem(VIEW_KEY);
    if (saved === "minimal" || saved === "standard" || saved === "advanced" || saved === "pota") return saved;
    // Someone who has used QSOXchange before keeps everything they had: Advanced. Someone new starts at Standard.
    return localStorage.getItem("qsoxchange.tiles.order") != null || localStorage.getItem(OLD_HIDDEN_KEY) != null
      ? "advanced"
      : "standard";
  } catch {
    return "standard";
  }
}

export const viewMode = $state({ mode: load() });

export function setViewMode(mode: ViewMode) {
  viewMode.mode = mode;
  try {
    localStorage.setItem(VIEW_KEY, mode);
  } catch {
    // Not kept: it lasts until QSOXchange closes.
  }
}

/** Where a view's hidden side panels are kept. Advanced carries on from the list kept before there were views. */
export const hiddenKey = (mode: ViewMode) => (mode === "advanced" ? OLD_HIDDEN_KEY : `${OLD_HIDDEN_KEY}.${mode}`);

/** The side panels each view hides until you change it: Minimal keeps only a contest's score and time. Park spots
 * are for an activation (the POTA view) and shown in an everyday log only when you bring them back. */
export const VIEW_PRESET_HIDDEN: Record<ViewMode, string[]> = {
  minimal: ["parkspots", "dxcc", "bands", "info", "conditions", "grayline", "map", "rotator", "contestBands", "onoff", "qsovalue", "pace", "missing", "gauges", "cluster", "dxped", "contests", "chase", "chat", "previous"],
  standard: ["parkspots", "conditions", "rotator", "dxped", "chat"],
  advanced: ["parkspots"],
  // An activation: its progress and who's been worked before, and nothing to scroll past in a pile-up.
  pota: ["dxcc", "bands", "info", "conditions", "grayline", "map", "rotator", "score", "time", "contestBands", "cluster", "dxped", "chase", "chat", "contests"],
};

/** Panels a view came to hide after its list could already be saved: each is added to a saved list once, so
 * someone who brings it back keeps it. */
const LATER_HIDDEN: Record<ViewMode, string[]> = { minimal: ["parkspots", "pace", "missing", "gauges", "contests", "onoff", "qsovalue", "grayline"], standard: ["parkspots"], advanced: ["parkspots"], pota: ["contests", "grayline"] };

/** A view's saved hidden list with the panels it has come to hide since added, once each. */
export function withLaterHidden(mode: ViewMode, saved: string[]): string[] {
  const doneKey = `${hiddenKey(mode)}.added`;
  try {
    const done: string[] = JSON.parse(localStorage.getItem(doneKey) ?? "[]");
    const todo = LATER_HIDDEN[mode].filter((t) => !done.includes(t));
    if (!todo.length) return saved;
    const next = [...saved, ...todo.filter((t) => !saved.includes(t))];
    localStorage.setItem(hiddenKey(mode), JSON.stringify(next));
    localStorage.setItem(doneKey, JSON.stringify([...done, ...todo]));
    return next;
  } catch {
    return saved;
  }
}

/** A view's hidden list is being saved from what's on screen: it has every later panel already. */
export function saveHidden(mode: ViewMode, list: string[]) {
  localStorage.setItem(hiddenKey(mode), JSON.stringify(list));
  localStorage.setItem(`${hiddenKey(mode)}.added`, JSON.stringify(LATER_HIDDEN[mode]));
}

const BEFORE_POTA_KEY = "qsoxchange.view.beforePota";

/** A log was opened: a POTA log goes to the POTA view (remembering the view it came from), and any other log
 * leaves the POTA view for that one. Choosing a view by hand while a log is open is kept until the next log. */
export function viewForLog(pota: boolean) {
  if (pota && viewMode.mode !== "pota") {
    try {
      localStorage.setItem(BEFORE_POTA_KEY, viewMode.mode);
    } catch {
      // Not kept: Standard is gone back to.
    }
    setViewMode("pota");
  } else if (!pota && viewMode.mode === "pota") {
    let before: string | null = null;
    try {
      before = localStorage.getItem(BEFORE_POTA_KEY);
    } catch {
      // Standard, below.
    }
    setViewMode(before === "minimal" || before === "advanced" ? before : "standard");
  }
}
