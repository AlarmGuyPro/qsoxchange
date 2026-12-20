// The multipliers still to work, asked for once for the panels that show them (Missing mults and the gauges), not
// once by each, after every contact.
import { api, type LogView, type MissingMults } from "$lib/api";

let last: { key: string; p: Promise<MissingMults[]> } | null = null;

/** The open log's multipliers still to work: the same answer for every panel asking about the same log as it is. */
export function missingMults(view: LogView): Promise<MissingMults[]> {
  const key = `${view.contest.id}|${view.setup.start}|${view.setup.station.callsign}|${view.qsos.length}`;
  if (last?.key !== key) {
    const p = api.contestMissing();
    last = { key, p };
    // A failed answer isn't kept: the next panel asks again.
    p.catch(() => {
      if (last?.p === p) last = null;
    });
  }
  return last.p;
}
