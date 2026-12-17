// The other logs' part of the worked index, fetched when a log is opened, shared by every panel in a window.
import { api, type QsoRow } from "./api";
import { workedIndex, type Worked, type WorkedIndex } from "./needed";

let all = $state.raw<Worked[]>([]);

export async function loadWorked() {
  try {
    all = await api.workedAll();
  } catch {
    // Without it, the open log alone tells what's needed.
  }
}

const cache = new WeakMap<readonly QsoRow[], { all: Worked[]; ix: WorkedIndex }>();

/** Made once per version of the log and of the other logs, however many panels ask. */
export function needIndex(qsos: readonly QsoRow[]): WorkedIndex {
  const others = all;
  let hit = cache.get(qsos);
  if (hit?.all !== others) cache.set(qsos, (hit = { all: others, ix: workedIndex(others, qsos) }));
  return hit.ix;
}
