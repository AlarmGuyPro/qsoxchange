// The open database's chase list, shared by the panel and the alerts.
import { api } from "./api";
import { chaseDone, chaseMatches, type ChaseItem } from "./chase";
import type { WorkedIndex } from "./needed";

let items = $state.raw<ChaseItem[]>([]);
/** The bands each chased call has been worked on, across every log. */
let calls = $state.raw<Map<string, string[]>>(new Map());

export const chase = {
  get items() {
    return items;
  },
  get calls() {
    return calls;
  },
};

export async function loadChase() {
  try {
    items = (await api.chaseGet()) as ChaseItem[];
  } catch {
    items = [];
  }
  await refreshChaseCalls();
}

export async function saveChase(next: ChaseItem[]) {
  items = next;
  await api.chaseSet(next);
  await refreshChaseCalls();
}

/** Look again at what the chased calls have been worked on: after a contact is logged, say. */
export async function refreshChaseCalls() {
  const list = items.filter((i) => i.kind === "call" && i.call).map((i) => i.call!);
  if (!list.length) {
    calls = new Map();
    return;
  }
  try {
    const bands = await api.bandsWorked(list);
    calls = new Map(list.map((c, i) => [c, bands[i]]));
  } catch {
    // Kept as it was.
  }
}

/** The chase item a station is, if it's still wanted. */
export function chased(ix: WorkedIndex, call: string, dxcc: number | null | undefined, band: string | null | undefined): ChaseItem | null {
  return items.find((i) => chaseMatches(i, call, dxcc, band) && !chaseDone(i, ix, calls)) ?? null;
}
